//! Rust port of `build/public-session-supervisor.py`.
//!
//! Single-threaded, unrouted process supervisor for the public-session
//! helper. This component supplies process transport only. Its caller-selected
//! paths do not authenticate a public generation, establish a trusted broker,
//! validate mount topology, or provide same-user isolation. It captures the
//! current namespace descriptors and passes them to the existing fixed-argv
//! helper. It does not invoke a shell.

use std::{
  fmt,
  fs::File,
  io::Read,
  os::fd::{
    AsRawFd,
    RawFd,
  },
  path::{
    Path,
    PathBuf,
  },
  process::Stdio,
  time::Instant,
};

pub(super) const FRAME_LIMIT: usize = 8 * 1024 * 1024;
pub(super) const QUEUE_LIMIT: usize = 16 * 1024 * 1024;
pub(super) const STDERR_CAPTURE_LIMIT: usize = 64 * 1024;
pub(super) const READ_SIZE: usize = 64 * 1024;
pub(super) const SHUTDOWN_GRACE_SECONDS: f64 = 1.0;
// Leave more than the broker's 15-second MCP request timeout after input EOF.
// This remains a bounded prototype contract, not a guarantee for queued work.
pub(super) const EOF_GRACE_SECONDS: f64 = 30.0;
pub(super) const REAP_GRACE_SECONDS: f64 = 2.0;
pub(super) const DIAGNOSTIC_FLUSH_SECONDS: f64 = 0.25;
pub(super) const ATTESTED_CLEANUP_EXIT: i32 = 74;

const O_RDONLY: i32 = 0;
const O_WRONLY: i32 = 1;
const O_NONBLOCK: i32 = rustix::fs::OFlags::NONBLOCK.bits() as i32;
const O_CLOEXEC: i32 = rustix::fs::OFlags::CLOEXEC.bits() as i32;
const S_IFMT: u32 = 0o17_0000;
const S_IFREG: u32 = 0o10_0000;
const S_IFIFO: u32 = 0o10_000;

/// An invalid supervisor input or bounded relay failure.
#[derive(Debug)]
pub(crate) struct SupervisorError(String);

impl SupervisorError {
  pub(super) fn new(message: impl Into<String>) -> Self {
    Self(message.into())
  }
}

impl fmt::Display for SupervisorError {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    formatter.write_str(&self.0)
  }
}

pub(super) type Result<T> = std::result::Result<T, SupervisorError>;

fn task_count() -> usize {
  std::fs::read_dir("/proc/self/task")
    .map(|entries| entries.count())
    .unwrap_or(0)
}

fn executable(value: &str, label: &str) -> Result<String> {
  let path = PathBuf::from(value);
  if !path.is_absolute() {
    return Err(SupervisorError::new(format!("{label} must be an absolute path")));
  }
  let (resolved, mode) = match std::fs::canonicalize(&path)
    .and_then(|resolved| std::fs::metadata(&resolved).map(|metadata| (resolved, metadata.permissions())))
  {
    Ok(parts) => parts,
    Err(error) => {
      return Err(SupervisorError::new(format!("{label} cannot be resolved: {error}")));
    }
  };
  use std::os::unix::fs::PermissionsExt as _;
  let bits = mode.mode();
  if resolved != path || bits & S_IFMT != S_IFREG || bits & 0o111 == 0 {
    return Err(SupervisorError::new(format!(
      "{label} must be a canonical executable file"
    )));
  }
  Ok(value.to_string())
}

fn config_path(value: &str) -> Result<String> {
  let path = PathBuf::from(value);
  if !path.is_absolute() {
    return Err(SupervisorError::new("config must be an absolute path"));
  }
  let (resolved, mode) = match std::fs::canonicalize(&path)
    .and_then(|resolved| std::fs::metadata(&resolved).map(|metadata| (resolved, metadata.permissions())))
  {
    Ok(parts) => parts,
    Err(error) => {
      return Err(SupervisorError::new(format!("config cannot be resolved: {error}")));
    }
  };
  use std::os::unix::fs::PermissionsExt as _;
  if resolved != path || mode.mode() & S_IFMT != S_IFREG {
    return Err(SupervisorError::new("config must be a canonical regular file"));
  }
  Ok(value.to_string())
}

/// The Python suite's `mock.patch` targets map onto these seams.
#[cfg(test)]
pub(super) mod hooks {
  use super::*;

  thread_local! {
    static OPEN: std::cell::RefCell<Option<Box<dyn FnMut(&str, i32) -> Result<File>>>> =
      const { std::cell::RefCell::new(None) };
    static FSTAT: std::cell::RefCell<Option<Box<dyn FnMut(RawFd) -> std::io::Result<(u64, u64, u32)>>>> =
      const { std::cell::RefCell::new(None) };
    static FCNTL_GETFL: std::cell::RefCell<Option<Box<dyn FnMut(RawFd) -> std::io::Result<i32>>>> =
      const { std::cell::RefCell::new(None) };
  }

  pub(super) fn set_open(hook: Box<dyn FnMut(&str, i32) -> Result<File>>) {
    OPEN.with(|cell| *cell.borrow_mut() = Some(hook));
  }

  pub(super) fn open_override(path: &str, flags: i32) -> Option<Result<File>> {
    OPEN.with(|cell| {
      let mut borrowed = cell.borrow_mut();
      borrowed.as_mut().map(|hook| hook(path, flags))
    })
  }

  pub(super) fn set_fstat(hook: Box<dyn FnMut(RawFd) -> std::io::Result<(u64, u64, u32)>>) {
    FSTAT.with(|cell| *cell.borrow_mut() = Some(hook));
  }

  pub(super) fn fstat_override(fd: RawFd) -> Option<std::io::Result<(u64, u64, u32)>> {
    FSTAT.with(|cell| {
      let mut borrowed = cell.borrow_mut();
      borrowed.as_mut().map(|hook| hook(fd))
    })
  }

  pub(super) fn set_fcntl_getfl(hook: Box<dyn FnMut(RawFd) -> std::io::Result<i32>>) {
    FCNTL_GETFL.with(|cell| *cell.borrow_mut() = Some(hook));
  }

  pub(super) fn fcntl_getfl_override(fd: RawFd) -> Option<std::io::Result<i32>> {
    FCNTL_GETFL.with(|cell| {
      let mut borrowed = cell.borrow_mut();
      borrowed.as_mut().map(|hook| hook(fd))
    })
  }
}

fn hooked_open(path: &str, flags: i32) -> Result<File> {
  #[cfg(test)]
  if let Some(result) = hooks::open_override(path, flags) {
    return result;
  }
  use std::os::unix::fs::OpenOptionsExt as _;
  std::fs::OpenOptions::new()
    .read((flags & O_WRONLY) == 0)
    .write((flags & O_WRONLY) != 0)
    .custom_flags(flags & !O_WRONLY)
    .open(path)
    .map_err(|error| SupervisorError::new(format!("{error}")))
}

/// `(dev, ino, mode)` of a descriptor, through the test seam.
fn hooked_fstat(fd: RawFd) -> std::io::Result<(u64, u64, u32)> {
  #[cfg(test)]
  if let Some(result) = hooks::fstat_override(fd) {
    return result;
  }
  std::fs::metadata(format!("/proc/self/fd/{fd}")).map(|metadata| {
    use std::os::unix::fs::MetadataExt as _;
    (metadata.dev(), metadata.ino(), metadata.mode())
  })
}

fn hooked_fcntl_getfl(fd: RawFd) -> std::io::Result<i32> {
  #[cfg(test)]
  if let Some(result) = hooks::fcntl_getfl_override(fd) {
    return result;
  }
  syscalls::get_status_flags(fd)
}

fn open_namespace(name: &str) -> Result<File> {
  let path = format!("/proc/self/ns/{name}");
  let descriptor = match hooked_open(&path, O_RDONLY | O_CLOEXEC) {
    Ok(descriptor) => descriptor,
    Err(error) => {
      return Err(SupervisorError::new(format!(
        "cannot capture current {name} namespace: {error}"
      )));
    }
  };
  match hooked_fstat(descriptor.as_raw_fd()) {
    Ok((_, _, mode)) if mode & S_IFMT == S_IFREG => Ok(descriptor),
    Ok(_) => Err(SupervisorError::new(format!(
      "current {name} namespace FD is not regular"
    ))),
    Err(error) => Err(SupervisorError::new(format!(
      "cannot capture current {name} namespace: {error}"
    ))),
  }
}

fn assert_namespace_pair(mount_fd: RawFd, user_fd: RawFd) -> Result<()> {
  match syscalls::namespace_type(mount_fd) {
    Ok(kind) if kind == syscalls::CLONE_NEWNS => {}
    Ok(_) => {
      return Err(SupervisorError::new("captured mount namespace has the wrong type"));
    }
    Err(error) => {
      return Err(SupervisorError::new(format!(
        "cannot validate captured namespace ownership: {error}"
      )));
    }
  }
  match syscalls::namespace_type(user_fd) {
    Ok(kind) if kind == syscalls::CLONE_NEWUSER => {}
    Ok(_) => {
      return Err(SupervisorError::new("captured user namespace has the wrong type"));
    }
    Err(error) => {
      return Err(SupervisorError::new(format!(
        "cannot validate captured namespace ownership: {error}"
      )));
    }
  }
  let owner = match syscalls::namespace_owner_userns(mount_fd) {
    Ok(owner) => owner,
    Err(error) => {
      return Err(SupervisorError::new(format!(
        "cannot validate captured namespace ownership: {error}"
      )));
    }
  };
  let owner_stat = hooked_fstat(owner.as_raw_fd());
  let user_stat = hooked_fstat(user_fd);
  let mismatch = match (owner_stat, user_stat) {
    (Ok((owner_dev, owner_ino, _)), Ok((user_dev, user_ino, _))) => (owner_dev, owner_ino) != (user_dev, user_ino),
    (Err(error), _) | (_, Err(error)) => {
      return Err(SupervisorError::new(format!(
        "cannot validate captured namespace ownership: {error}"
      )));
    }
  };
  if mismatch {
    return Err(SupervisorError::new(
      "captured mount namespace has a different user owner",
    ));
  }
  Ok(())
}

fn arm_broker_death_signal(expected_broker_pid: i32) -> Result<()> {
  if expected_broker_pid <= 1 || syscalls::getppid() != expected_broker_pid {
    return Err(SupervisorError::new("supervisor parent does not match the broker PID"));
  }
  if let Err(error) = syscalls::set_pdeathsig(libc_sig::SIGTERM) {
    return Err(SupervisorError::new(format!("{error}")));
  }
  if syscalls::getppid() != expected_broker_pid {
    syscalls::raise_signal(libc_sig::SIGTERM);
  }
  Ok(())
}

pub(super) fn leader_exit_info(pid: i32) -> Result<bool> {
  match syscalls::waitid_direct_child(pid) {
    Ok(observed) => Ok(observed),
    Err(error) if error.raw_os_error() == Some(libc_err::ECHILD) => Err(SupervisorError::new(
      "owned child was reaped before process-group cleanup",
    )),
    Err(error) if error.kind() == std::io::ErrorKind::Unsupported => Err(SupervisorError::new(
      "Linux waitid(WNOWAIT) is required for safe group cleanup",
    )),
    Err(error) => Err(SupervisorError::new(format!("{error}"))),
  }
}

pub(super) fn signal_owned_group(pgid: i32, number: i32, anchor_confirmed: bool, reaped: bool) -> Result<()> {
  if !anchor_confirmed || reaped {
    return Err(SupervisorError::new(
      "refusing process-group signal after child was reaped",
    ));
  }
  match syscalls::signal_process_group(pgid, number) {
    Ok(()) => Ok(()),
    Err(error) if error.raw_os_error() == Some(libc_err::ESRCH) => Ok(()),
    Err(error) => Err(SupervisorError::new(format!("{error}"))),
  }
}

pub(super) fn reap_owned_descendants(deadline: Instant) -> bool {
  while Instant::now() < deadline {
    match syscalls::waitid_any_child_wall() {
      Ok(true) | Err(_) => return true,
      Ok(false) => std::thread::sleep(std::time::Duration::from_millis(20)),
    }
  }
  false
}

fn independent_nonblocking_stdio(fd: RawFd, flags: i32, label: &str) -> Result<File> {
  let outcome = (|| -> Result<File> {
    let (original_dev, original_ino, mode) = hooked_fstat(fd)
      .map_err(|error| SupervisorError::new(format!("cannot establish bounded MCP {label}: {error}")))?;
    if mode & S_IFMT != S_IFIFO {
      return Err(SupervisorError::new(format!("MCP {label} must be a pipe")));
    }
    let opened = hooked_open(&format!("/proc/self/fd/{fd}"), flags | O_NONBLOCK | O_CLOEXEC)
      .map_err(|error| SupervisorError::new(format!("cannot establish bounded MCP {label}: {error}")))?;
    let (dev, ino, current_mode) = hooked_fstat(opened.as_raw_fd())
      .map_err(|error| SupervisorError::new(format!("cannot establish bounded MCP {label}: {error}")))?;
    if (dev, ino, current_mode & S_IFMT) != (original_dev, original_ino, mode & S_IFMT) {
      return Err(SupervisorError::new(format!(
        "MCP {label} identity changed while opening"
      )));
    }
    let status = hooked_fcntl_getfl(fd)
      .map_err(|error| SupervisorError::new(format!("cannot establish bounded MCP {label}: {error}")))?;
    if status & O_NONBLOCK != 0 {
      return Err(SupervisorError::new(format!(
        "MCP {label} unexpectedly shares nonblocking flags"
      )));
    }
    Ok(File::from(opened))
  })();
  outcome
}

/// Buffers partial JSON-RPC lines and releases only complete bounded frames.
fn complete_frames(pending: &mut Vec<u8>, chunk: &[u8], label: &str) -> Result<Vec<u8>> {
  let mut complete = Vec::new();
  for byte in chunk {
    if *byte == 0x0A {
      if pending.len() > FRAME_LIMIT {
        return Err(SupervisorError::new(format!(
          "MCP {label} frame exceeds {FRAME_LIMIT} bytes"
        )));
      }
      pending.push(*byte);
      complete.extend_from_slice(pending);
      pending.clear();
    } else {
      pending.push(*byte);
      if pending.len() > FRAME_LIMIT {
        return Err(SupervisorError::new(format!(
          "MCP {label} frame exceeds {FRAME_LIMIT} bytes"
        )));
      }
    }
  }
  Ok(complete)
}

/// Best-effort, nonblocking stderr flush with a fixed wall-time bound.
fn flush_diagnostics(file: &File, content: &[u8]) {
  use std::io::Write as _;
  let mut writer = file;
  let deadline = Instant::now() + std::time::Duration::from_secs_f64(DIAGNOSTIC_FLUSH_SECONDS);
  let mut offset = 0;
  while offset < content.len() {
    let now = Instant::now();
    if now >= deadline {
      return;
    }
    let remaining = deadline - now;
    let writable = {
      use rustix::event::{
        PollFd,
        PollFlags,
        Timespec,
        poll,
      };
      let mut pollfds = [PollFd::new(&file, PollFlags::OUT)];
      let timespan = Timespec {
        tv_sec: remaining.as_secs() as _,
        tv_nsec: remaining.subsec_nanos() as _,
      };
      matches!(poll(&mut pollfds, Some(&timespan)), Ok(ready) if ready > 0)
    };
    if !writable {
      return;
    }
    let end = (offset + READ_SIZE).min(content.len());
    match writer.write(&content[offset..end]) {
      Ok(written) => offset += written,
      Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => continue,
      Err(_) => return,
    }
  }
}

/// Emit a short launch diagnostic without blocking on broker stderr.
fn report_error(error: &SupervisorError) {
  let descriptor = match hooked_open("/proc/self/fd/2", O_WRONLY | O_NONBLOCK | O_CLOEXEC) {
    Ok(descriptor) => descriptor,
    Err(_) => return,
  };
  if let Ok((_, _, mode)) = hooked_fstat(descriptor.as_raw_fd()) {
    if mode & S_IFMT != S_IFIFO {
      return;
    }
  } else {
    return;
  }
  let message = format!("public session supervisor failed closed: {error}\n");
  let bytes = message.as_bytes();
  flush_diagnostics(&descriptor, &bytes[..bytes.len().min(2048)]);
}

fn arguments(argv: &[String]) -> Result<(i32, String, String, String, String)> {
  let expected = ["--broker-pid", "--unshare", "--runtime-python", "--helper", "--config"];
  let positional_ok = argv.len() == 10
    && [0usize, 2, 4, 6, 8]
      .iter()
      .zip(expected)
      .all(|(index, flag)| argv[*index] == flag);
  if !positional_ok {
    return Err(SupervisorError::new(
      "expected exactly fixed broker/unshare/runtime/helper/config argv",
    ));
  }
  let broker_pid = match argv[1].parse::<i32>() {
    Ok(pid) => pid,
    Err(_) => {
      return Err(SupervisorError::new("broker PID must be a decimal integer"));
    }
  };
  if broker_pid <= 1 {
    return Err(SupervisorError::new("broker PID must be greater than one"));
  }
  Ok((
    broker_pid,
    argv[3].clone(),
    argv[5].clone(),
    argv[7].clone(),
    argv[9].clone(),
  ))
}

mod libc_err {
  pub(super) const ECHILD: i32 = 10;
  pub(super) const ESRCH: i32 = 3;
}

mod libc_sig {
  pub(super) const SIGTERM: i32 = 15;
  pub(super) const SIGINT: i32 = 2;
  pub(super) const SIGHUP: i32 = 1;
  pub(super) const SIGPIPE: i32 = 13;
  pub(super) const SIGKILL: i32 = 9;
}

/// Validates the fixed argv and supervises the helper until bounded shutdown.
pub(super) fn supervise(
  runtime_python: &str,
  helper: &str,
  config: &str,
  unshare: &str,
  attest_cleanup: bool,
) -> Result<i32> {
  if task_count() != 1 {
    return Err(SupervisorError::new("supervisor must remain single-threaded"));
  }
  let runtime_python = executable(runtime_python, "runtime Python")?;
  let helper = executable(helper, "helper")?;
  let unshare = executable(unshare, "unshare")?;
  let config = config_path(config)?;
  if attest_cleanup {
    syscalls::set_child_subreaper().map_err(|error| SupervisorError::new(format!("{error}")))?;
  }

  let mut opened: Vec<File> = Vec::new();
  let setup = (|| -> Result<()> {
    opened.push(independent_nonblocking_stdio(0, O_RDONLY, "stdin")?);
    opened.push(independent_nonblocking_stdio(1, O_WRONLY, "stdout")?);
    opened.push(independent_nonblocking_stdio(2, O_WRONLY, "stderr")?);
    opened.push(open_namespace("mnt")?);
    opened.push(open_namespace("user")?);
    assert_namespace_pair(opened[3].as_raw_fd(), opened[4].as_raw_fd())?;
    Ok(())
  })();
  if let Err(error) = setup {
    drop(opened);
    return Err(error);
  }
  let mut opened = opened;
  let user_fd = opened.pop().expect("user fd");
  let mount_fd = opened.pop().expect("mount fd");
  let client_err = opened.pop().expect("client err");
  let client_out = opened.pop().expect("client out");
  let client_in = opened.pop().expect("client in");

  // SIGCHLD may arrive ignored from the broker; waitid needs the default.
  syscalls::reset_signal_default(17).map_err(|error| SupervisorError::new(format!("{error}")))?;
  for number in [libc_sig::SIGTERM, libc_sig::SIGINT, libc_sig::SIGHUP] {
    syscalls::install_signal_recorder(number).map_err(|error| SupervisorError::new(format!("{error}")))?;
  }

  // The helper self-checks that its direct parent is still the spawning
  // supervisor (the SoT `_pdeathsig` guard): the expected pid is this
  // process's own id, not the broker's.
  let parent_pid = std::process::id() as i32;
  let mut command = std::process::Command::new(&unshare);
  command
    .args([
      "--user",
      "--map-root-user",
      "--mount",
      "--propagation",
      "private",
      "--",
      &runtime_python,
      &helper,
      "--config",
      &config,
      "--outer-mount-fd",
      &mount_fd.as_raw_fd().to_string(),
      "--outer-user-fd",
      &user_fd.as_raw_fd().to_string(),
      "--operator-uid",
      &syscalls::effective_uid().to_string(),
      "--operator-gid",
      &syscalls::effective_gid().to_string(),
    ])
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .env_clear()
    .env(
      "PATH",
      Path::new(&runtime_python)
        .parent()
        .unwrap_or(Path::new(""))
        .to_string_lossy()
        .as_ref(),
    )
    .env("LANG", "C")
    .env("LC_ALL", "C");
  for fd in [mount_fd.as_raw_fd(), user_fd.as_raw_fd()] {
    syscalls::set_inheritable(fd, true).map_err(|error| SupervisorError::new(format!("{error}")))?;
  }
  let preexec = syscalls::Preexec {
    setsid: true,
    pdeathsig: Some(libc_sig::SIGKILL),
    expected_parent: Some(parent_pid),
    ignore_sigchld: false,
  };
  let spawned = syscalls::spawn_preexec(&mut command, &preexec);
  for fd in [mount_fd.as_raw_fd(), user_fd.as_raw_fd()] {
    let _ = syscalls::set_inheritable(fd, false);
  }
  let mut child = match spawned {
    Ok(child) => child,
    Err(error) => {
      return Err(SupervisorError::new(format!("{error}")));
    }
  };
  // The outer namespace reference only establishes the child's invocation
  // context; it must not survive into the relay.
  drop(mount_fd);
  drop(user_fd);

  let mut child_stdin = child.stdin.take();
  let mut child_stdout = child.stdout.take();
  let mut child_stderr = child.stderr.take();
  for fd in [
    child_stdin.as_ref().map(|stream| stream.as_raw_fd()),
    child_stdout.as_ref().map(|stream| stream.as_raw_fd()),
    child_stderr.as_ref().map(|stream| stream.as_raw_fd()),
  ] {
    if let Some(fd) = fd {
      syscalls::set_nonblocking(fd).map_err(|error| SupervisorError::new(format!("{error}")))?;
    }
  }

  let mut child_input: Vec<u8> = Vec::new();
  let mut client_output: Vec<u8> = Vec::new();
  let mut stderr_capture: Vec<u8> = Vec::new();
  let mut input_frame: Vec<u8> = Vec::new();
  let mut output_frame: Vec<u8> = Vec::new();
  let mut input_eof = false;
  let mut child_stdout_eof = false;
  let mut child_stderr_eof = false;
  let mut requested_signal: i32 = 0;
  let mut signal_forwarded = false;
  let mut shutdown_deadline: Option<Instant> = None;
  let mut killed_at: Option<Instant> = None;
  let mut group_anchor_confirmed = false;
  let mut forced_shutdown = false;
  let child_pid = child.id() as i32;

  let outcome = (|| -> Result<i32> {
    loop {
      let now = Instant::now();
      let recorded = syscalls::RECORDED_SIGNAL.load(std::sync::atomic::Ordering::Relaxed);
      if recorded != 0 {
        requested_signal = recorded;
      }
      let exit_observed = leader_exit_info(child_pid)?;
      group_anchor_confirmed = true;
      if exit_observed && killed_at.is_none() {
        // The unreaped leader keeps its PID/PGID reserved while any
        // descendants are stopped.
        signal_owned_group(child_pid, libc_sig::SIGKILL, group_anchor_confirmed, false)?;
        killed_at = Some(now);
      }
      if requested_signal != 0 && !signal_forwarded {
        if !exit_observed {
          forced_shutdown = true;
        }
        signal_owned_group(child_pid, libc_sig::SIGTERM, group_anchor_confirmed, false)?;
        signal_forwarded = true;
        shutdown_deadline = Some(now + std::time::Duration::from_secs_f64(SHUTDOWN_GRACE_SECONDS));
      }
      if input_eof && shutdown_deadline.is_none() {
        shutdown_deadline = Some(now + std::time::Duration::from_secs_f64(EOF_GRACE_SECONDS));
      }
      if let Some(deadline) = shutdown_deadline {
        if now >= deadline && killed_at.is_none() {
          forced_shutdown = true;
          signal_owned_group(child_pid, libc_sig::SIGKILL, group_anchor_confirmed, false)?;
          killed_at = Some(now);
        }
      }

      if exit_observed && child_stdout_eof && child_stderr_eof && client_output.is_empty() {
        break;
      }
      if let Some(killed) = killed_at {
        if now.duration_since(killed) > std::time::Duration::from_secs_f64(REAP_GRACE_SECONDS) {
          return Err(SupervisorError::new(
            "owned process group did not close its output pipes",
          ));
        }
      }

      let mut timeout = std::time::Duration::from_secs_f64(0.1);
      if let Some(deadline) = shutdown_deadline {
        timeout = timeout.min(deadline.saturating_duration_since(now));
      }

      #[derive(Clone, Copy, PartialEq)]
      enum Kind {
        ClientIn,
        ChildOut,
        ChildErr,
        ChildIn,
        ClientOut,
      }
      use rustix::event::{
        PollFd,
        PollFlags,
        Timespec,
        poll,
      };
      let mut kinds: Vec<Kind> = Vec::new();
      let mut pollfds: Vec<PollFd<'_>> = Vec::new();
      if !input_eof {
        pollfds.push(PollFd::new(&client_in, PollFlags::IN));
        kinds.push(Kind::ClientIn);
      }
      if let Some(stream) = &child_stdout {
        pollfds.push(PollFd::new(stream, PollFlags::IN));
        kinds.push(Kind::ChildOut);
      }
      if let Some(stream) = &child_stderr {
        pollfds.push(PollFd::new(stream, PollFlags::IN));
        kinds.push(Kind::ChildErr);
      }
      if !child_input.is_empty() && child_stdin.is_some() {
        pollfds.push(PollFd::new(child_stdin.as_ref().expect("child stdin"), PollFlags::OUT));
        kinds.push(Kind::ChildIn);
      }
      if !client_output.is_empty() {
        pollfds.push(PollFd::new(&client_out, PollFlags::OUT));
        kinds.push(Kind::ClientOut);
      }
      {
        let timespan = Timespec {
          tv_sec: timeout.as_secs() as _,
          tv_nsec: timeout.subsec_nanos() as _,
        };
        match poll(&mut pollfds, Some(&timespan)) {
          Ok(_) => {}
          Err(rustix::io::Errno::INTR) => continue,
          Err(error) => {
            return Err(SupervisorError::new(format!(
              "cannot poll bounded supervisor streams: {}",
              std::io::Error::from(error)
            )));
          }
        }
      }
      let mut ready: Vec<Kind> = Vec::new();
      for (index, pollfd) in pollfds.iter().enumerate() {
        if !pollfd.revents().is_empty() {
          ready.push(kinds[index]);
        }
      }
      for kind in ready {
        match kind {
          Kind::ClientIn => {
            let mut buffer = [0u8; READ_SIZE];
            let read;
            match (&client_in).read(&mut buffer) {
              Ok(count) => read = count,
              Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
              Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => continue,
              Err(error) => return Err(SupervisorError::new(format!("{error}"))),
            }
            if read == 0 {
              if !input_frame.is_empty() {
                return Err(SupervisorError::new("MCP request ended with an incomplete frame"));
              }
              input_eof = true;
              if child_input.is_empty() && child_stdin.is_some() {
                child_stdin = None;
              }
              continue;
            }
            let framed = complete_frames(&mut input_frame, &buffer[..read], "request")?;
            if child_input.len() + framed.len() > QUEUE_LIMIT {
              return Err(SupervisorError::new("MCP request queue exceeded its bound"));
            }
            child_input.extend_from_slice(&framed);
          }
          Kind::ChildIn => {
            use std::io::Write as _;
            let writable = std::cmp::min(READ_SIZE, child_input.len());
            match child_stdin
              .as_mut()
              .expect("child stdin")
              .write(&child_input[..writable])
            {
              Ok(written) => {
                child_input.drain(..written);
                if input_eof && child_input.is_empty() {
                  child_stdin = None;
                }
              }
              Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => {
                child_input.clear();
                child_stdin = None;
              }
              Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
              Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
              Err(error) => return Err(SupervisorError::new(format!("{error}"))),
            }
          }
          Kind::ChildOut => {
            let mut buffer = [0u8; READ_SIZE];
            let read;
            match child_stdout.as_mut().expect("child out").read(&mut buffer) {
              Ok(count) => read = count,
              Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
              Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => continue,
              Err(error) => return Err(SupervisorError::new(format!("{error}"))),
            }
            if read == 0 {
              if !output_frame.is_empty() {
                return Err(SupervisorError::new("MCP response ended with an incomplete frame"));
              }
              child_stdout_eof = true;
              child_stdout = None;
              continue;
            }
            let framed = complete_frames(&mut output_frame, &buffer[..read], "response")?;
            if client_output.len() + framed.len() > QUEUE_LIMIT {
              return Err(SupervisorError::new("MCP response queue exceeded its bound"));
            }
            client_output.extend_from_slice(&framed);
          }
          Kind::ChildErr => {
            let mut buffer = [0u8; READ_SIZE];
            let read;
            match child_stderr.as_mut().expect("child err").read(&mut buffer) {
              Ok(count) => read = count,
              Err(error) if error.kind() == std::io::ErrorKind::Interrupted => continue,
              Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => continue,
              Err(error) => return Err(SupervisorError::new(format!("{error}"))),
            }
            if read == 0 {
              child_stderr_eof = true;
              child_stderr = None;
              continue;
            }
            let remaining = STDERR_CAPTURE_LIMIT.saturating_sub(stderr_capture.len());
            if remaining > 0 {
              stderr_capture.extend_from_slice(&buffer[..read.min(remaining)]);
            }
          }
          Kind::ClientOut => {
            use std::io::Write as _;
            let writable = std::cmp::min(READ_SIZE, client_output.len());
            match (&client_out).write(&client_output[..writable]) {
              Ok(written) => {
                client_output.drain(..written);
              }
              Err(error) if error.kind() == std::io::ErrorKind::BrokenPipe => {
                client_output.clear();
                requested_signal = libc_sig::SIGPIPE;
              }
              Err(error) if error.kind() == std::io::ErrorKind::Interrupted => {}
              Err(error) if error.kind() == std::io::ErrorKind::WouldBlock => {}
              Err(error) => return Err(SupervisorError::new(format!("{error}"))),
            }
          }
        }
      }
    }
    // The leader remains unreaped through group signalling and is reaped once.
    let reap_deadline = Instant::now() + std::time::Duration::from_secs_f64(REAP_GRACE_SECONDS);
    let status = loop {
      match child.try_wait() {
        Ok(Some(exit)) => {
          use std::os::unix::process::ExitStatusExt as _;
          break exit.code().unwrap_or_else(|| -exit.signal().unwrap_or(0));
        }
        Ok(None) if Instant::now() >= reap_deadline => {
          return Err(SupervisorError::new("owned leader did not exit within the reap grace"));
        }
        Ok(None) => std::thread::sleep(std::time::Duration::from_millis(10)),
        Err(error) => return Err(SupervisorError::new(format!("{error}"))),
      }
    };
    if !attest_cleanup {
      return Ok(status);
    }

    // The fixed monitor may exit before its sandbox PID 1. The subreaper must
    // see its adopted children exit as well. This only covers the owned subtree.
    let descendants_reaped =
      reap_owned_descendants(Instant::now() + std::time::Duration::from_secs_f64(REAP_GRACE_SECONDS));
    if status != ATTESTED_CLEANUP_EXIT && !forced_shutdown && descendants_reaped {
      if status != 0 {
        let message = format!("helper exited unsuccessfully ({status}); owned descendants were reaped\n");
        let remaining = STDERR_CAPTURE_LIMIT.saturating_sub(stderr_capture.len());
        stderr_capture.extend_from_slice(&message.as_bytes()[..message.len().min(remaining)]);
      }
      return Ok(ATTESTED_CLEANUP_EXIT);
    }
    if !descendants_reaped || status == ATTESTED_CLEANUP_EXIT {
      return Ok(1);
    }
    Ok(status)
  })();

  if outcome.is_err() {
    // Best-effort stop of the owned group, like Python's BaseException path.
    let _ = leader_exit_info(child_pid);
    let _ = signal_owned_group(child_pid, libc_sig::SIGKILL, true, false);
    let reap_deadline = Instant::now() + std::time::Duration::from_secs_f64(REAP_GRACE_SECONDS);
    loop {
      match child.try_wait() {
        Ok(Some(_)) | Err(_) => break,
        Ok(None) if Instant::now() >= reap_deadline => break,
        Ok(None) => std::thread::sleep(std::time::Duration::from_millis(10)),
      }
    }
  }

  // Python's finally: bounded diagnostics flush, then close everything.
  if !stderr_capture.is_empty() {
    flush_diagnostics(&client_err, &stderr_capture);
  }
  drop(child_stdin);
  drop(child_stdout);
  drop(child_stderr);
  drop(child);
  drop(client_in);
  drop(client_out);
  drop(client_err);
  outcome
}

/// The `main()` contract: fixed argv, broker-death arming, bounded supervision.
pub(crate) fn run_main(argv: &[String]) -> Result<i32> {
  if task_count() != 1 {
    return Err(SupervisorError::new("supervisor must start single-threaded"));
  }
  let mut args = argv.to_vec();
  let attest_cleanup = args.last().map(|last| last == "--attest-cleanup").unwrap_or(false);
  if attest_cleanup {
    args.pop();
  }
  let (broker_pid, unshare, runtime_python, helper, config) = arguments(&args)?;
  arm_broker_death_signal(broker_pid)?;
  supervise(&runtime_python, &helper, &config, &unshare, attest_cleanup)
}

/// The `__main__` contract: report bounded failures to stderr and exit.
pub fn supervisor_main(argv: &[String]) -> i32 {
  match run_main(argv) {
    Ok(status) => status,
    Err(error) => {
      report_error(&error);
      1
    }
  }
}

#[cfg(test)]
#[path = "public_session_supervisor_tests.rs"]
mod tests;
