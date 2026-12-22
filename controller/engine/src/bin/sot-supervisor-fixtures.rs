//! Synthetic process roles for the public-session supervisor's process tests.
//!
//! The SoT suite scripts these roles as per-test Python snippets
//! (`tests/test_public_session_supervisor.py`): a `fake-unshare` shim, a
//! per-test `fake-helper.py`, and helpers spawned under `runtime_python`.
//! This single binary plays every role so the Rust port keeps byte-level
//! process parity without a Python fixture layer: tests hard-link (or copy)
//! it under a role name and pass that path to the supervisor; the argv[0]
//! basename selects the behavior.
//!
//! Roles:
//! - `fake-unshare`: assert the fixed unshare argv, then exec the payload
//!   after `--` (SoT setUp's fake-unshare.py).
//! - `fake-python`: mimic `<runtime-python> <helper> …` by exec'ing the
//!   helper path with argv[0] = helper path.
//! - `helper-echo`: verify the fixed helper argv and namespace fds, then
//!   echo stdin lines (test_fixed_argv_namespace_descriptors_and_mcp_lines).
//! - `helper-sleep6`: drain stdin, sleep six seconds, emit one response
//!   (test_response_after_input_eof_can_exceed_five_seconds).
//! - `helper-eof-ready-sleep60`: drain stdin, signal readiness, linger
//!   (test_signal_after_input_eof_still_stops_helper_promptly).
//! - `helper-term-ready-sleep60`: ignore SIGTERM, signal readiness, linger
//!   (test_signal_escalates_when_helper_ignores_sigterm).
//! - `helper-eof-drain`: drain stdin and exit cleanly (test_attests_a_normal_eof_exit).
//! - `helper-exit3`: fail immediately (test_failed_helper_can_attest_reaped_descendants).
//! - `helper-exit74`: exit with the attestation code to prove a helper exit
//!   code cannot attest supervisor cleanup.
//! - `helper-adopt-parent`: drain stdin, spawn the detached orphan sibling
//!   role, wait for its start signal, exit
//!   (test_attestation_waits_for_an_adopted_child_with_closed_stdio).
//! - `helper-adopt-orphan`: orphan helper for the adopted-child case; argv[1]
//!   is the marker path it touches after outliving its parent.
//! - `helper-stderr-flood`: write 128 KiB to stderr, answer, drain stdin
//!   (test_stderr_is_drained_and_capture_is_capped and the nonreading client).
//! - `helper-descendant-hold-stdio`: spawn a long-lived child that inherits
//!   stdio, record its pid in the marker, answer, exit
//!   (test_exited_leader_does_not_leave_descendant_holding_stdio).
//! - `helper-descendant-ready-sleep60`: same child, then readiness and linger
//!   (test_supervisor_signal_stops_its_owned_group, test_broker_parent_death_…).
//! - `helper-ready-sleep60`: readiness then linger
//!   (test_spawning_thread_exit_stops_supervisor_while_parent_lives).
//! - `helper-oversize-frame`: emit one 8 MiB + 1 frame
//!   (test_oversized_mcp_frame_fails_closed).
//! - `wrapper-parent`: spawn the supervisor command with `--broker-pid`
//!   inserted after the program path and wait (test_broker_parent_death_…).
//!
//! Marker paths for descendant-bearing roles are written beside the helper's
//! `--config` argument: `descendant.pid` in that directory.

use std::{
  io::{
    self,
    BufRead,
    Write,
  },
  os::unix::process::CommandExt,
  path::{
    Path,
    PathBuf,
  },
  process::{
    self,
    Command,
    Stdio,
  },
};

const READY_LINE: &[u8] = b"{\"ready\":true}\n";
const OK_LINE: &[u8] = b"{\"ok\":true}\n";
const STARTED_LINE: &[u8] = b"{\"started\":true}\n";
const STDERR_FLOOD_BYTES: usize = 128 * 1024;
const OVERSIZE_FRAME_BYTES: usize = 8 * 1024 * 1024 + 1;

fn main() {
  let argv0 = std::env::args_os().next().unwrap_or_default();
  let role = Path::new(&argv0)
    .file_name()
    .map(|name| name.to_string_lossy().into_owned())
    .unwrap_or_default();
  match role.as_str() {
    "fake-unshare" => unshare_shim(),
    "fake-python" => python_shim(),
    "helper-echo" => helper_echo(),
    "helper-sleep6" => helper_sleep6(),
    "helper-eof-ready-sleep60" => helper_eof_ready_sleep60(),
    "helper-term-ready-sleep60" => helper_term_ready_sleep60(),
    "helper-eof-drain" => helper_eof_drain(),
    "helper-exit3" => process::exit(3),
    "helper-exit74" => process::exit(74),
    "helper-adopt-parent" => helper_adopt_parent(),
    "helper-adopt-orphan" => helper_adopt_orphan(),
    "helper-stderr-flood" => helper_stderr_flood(),
    "helper-descendant-hold-stdio" => helper_descendant_hold_stdio(),
    "helper-descendant-ready-sleep60" => helper_descendant_ready_sleep60(),
    "helper-ready-sleep60" => helper_ready_sleep60(),
    "helper-ok-drain" => {
      assert_helper_contract();
      write_stdout(OK_LINE);
      drain_stdin();
    }
    "helper-sleep-forever" => {
      std::thread::sleep(std::time::Duration::from_secs(60));
    }
    "helper-oversize-frame" => helper_oversize_frame(),
    "wrapper-parent" => wrapper_parent(),
    other => {
      eprintln!("sot-supervisor-fixtures: unknown role {other:?}");
      process::exit(70);
    }
  }
}

fn user_args() -> Vec<String> {
  std::env::args().skip(1).collect()
}

fn write_stdout(bytes: &[u8]) {
  let mut stdout = io::stdout();
  stdout.write_all(bytes).expect("write stdout");
  stdout.flush().expect("flush stdout");
}

fn drain_stdin() {
  let stdin = io::stdin();
  let mut sink = io::sink();
  io::copy(&mut stdin.lock(), &mut sink).expect("drain stdin");
}

fn sibling_role(role: &str) -> PathBuf {
  let argv0 = std::env::args_os().next().unwrap_or_default();
  Path::new(&argv0)
    .parent()
    .map(|directory| directory.join(role))
    .expect("role path has a parent")
}

fn marker_path(args: &[String]) -> PathBuf {
  let position = args
    .iter()
    .position(|argument| argument == "--config")
    .expect("helper argv contains --config");
  Path::new(&args[position + 1])
    .parent()
    .expect("config path has a parent")
    .join("descendant.pid")
}

/// SoT setUp's fake-unshare.py: the fixed namespace argv must arrive
/// verbatim; everything after `--` replaces this process.
fn unshare_shim() {
  let args = user_args();
  assert!(
    args.len() >= 6
      && args[..5] == ["--user", "--map-root-user", "--mount", "--propagation", "private"],
    "fake-unshare received unexpected argv: {args:?}"
  );
  let index = args.iter().position(|argument| argument == "--").expect("`--` separator present");
  let payload = &args[index + 1..];
  assert!(!payload.is_empty(), "payload follows `--`");
  let error = Command::new(&payload[0]).args(&payload[1..]).exec();
  panic!("fake-unshare could not exec the payload: {error}");
}

/// Python receives `helper --config …`; it runs the helper with argv[0] =
/// helper path and argv[1:] unchanged. Exec'ing the helper binary directly
/// reproduces that argv exactly.
fn python_shim() {
  let args = user_args();
  assert!(!args.is_empty(), "fake-python received no helper path");
  let error = Command::new(&args[0]).args(&args[1..]).exec();
  panic!("fake-python could not exec the helper: {error}");
}

/// The fixed helper contract: argv is `--config cfg --outer-mount-fd N
/// --outer-user-fd N --operator-uid euid --operator-gid egid`; the namespace
/// fds must be live descriptors; then echo stdin lines.
fn helper_echo() {
  assert_helper_contract();
  let stdin = io::stdin();
  let mut stdout = io::stdout();
  for line in stdin.lock().lines() {
    let line = line.expect("read stdin line");
    stdout.write_all(line.as_bytes()).expect("echo line");
    stdout.write_all(b"\n").expect("echo newline");
    stdout.flush().expect("flush echo");
  }
}

/// Drain stdin first (input EOF), then answer well after the five-second
/// silence window: the supervisor must keep serving until the response.
fn helper_sleep6() {
  assert_helper_contract();
  drain_stdin();
  std::thread::sleep(std::time::Duration::from_secs(6));
  write_stdout(b"{\"ok\":true}\n");
}

fn helper_eof_ready_sleep60() {
  assert_helper_contract();
  drain_stdin();
  write_stdout(READY_LINE);
  std::thread::sleep(std::time::Duration::from_secs(60));
}

fn helper_term_ready_sleep60() {
  assert_helper_contract();
  syscalls::ignore_signal(libc_signal::SIGTERM).expect("ignore SIGTERM");
  write_stdout(READY_LINE);
  std::thread::sleep(std::time::Duration::from_secs(60));
}

fn helper_eof_drain() {
  assert_helper_contract();
  drain_stdin();
}

fn helper_adopt_parent() {
  assert_helper_contract();
  drain_stdin();
  let args = user_args();
  let marker = marker_path(&args);
  let (mut reader, writer) = std::io::pipe().expect("create adoption pipe");
  let mut child = syscalls::spawn_preexec(
    Command::new(sibling_role("helper-adopt-orphan"))
      .arg(&marker)
      .stdin(Stdio::null())
      .stdout(Stdio::from(writer))
      .stderr(Stdio::null()),
    &syscalls::Preexec {
      setsid: true,
      pdeathsig: None,
      expected_parent: None,
      ignore_sigchld: false,
    },
  )
  .expect("spawn adopted orphan");
  let mut signal = [0_u8; 1];
  use io::Read as _;
  reader.read_exact(&mut signal).expect("read orphan start signal");
  assert_eq!(signal, *b"R", "orphan start signal");
  drop(reader);
  // The orphan must outlive this helper: do not wait for the child.
  drop(child);
}

fn helper_adopt_orphan() {
  let args = user_args();
  let marker = PathBuf::from(args.first().expect("orphan marker path"));
  write_stdout(b"R");
  for fd in [0, 1, 2] {
    let _ = syscalls::close(fd);
  }
  std::thread::sleep(std::time::Duration::from_millis(300));
  std::fs::write(&marker, b"").expect("touch adoption marker");
  process::exit(0);
}

fn helper_stderr_flood() {
  assert_helper_contract();
  io::stderr()
    .write_all(&vec![b'x'; STDERR_FLOOD_BYTES])
    .expect("flood stderr");
  io::stderr().flush().expect("flush stderr flood");
  write_stdout(OK_LINE);
  drain_stdin();
}

fn helper_descendant_hold_stdio() {
  assert_helper_contract();
  spawn_descendant();
  write_stdout(STARTED_LINE);
}

fn helper_descendant_ready_sleep60() {
  assert_helper_contract();
  spawn_descendant();
  write_stdout(READY_LINE);
  std::thread::sleep(std::time::Duration::from_secs(60));
}

fn helper_ready_sleep60() {
  assert_helper_contract();
  write_stdout(READY_LINE);
  std::thread::sleep(std::time::Duration::from_secs(60));
}

fn helper_oversize_frame() {
  assert_helper_contract();
  io::stdout()
    .write_all(&vec![b'x'; OVERSIZE_FRAME_BYTES])
    .expect("write oversize frame");
  io::stdout().flush().expect("flush oversize frame");
  drain_stdin();
}

/// Spawns the supervisor command with `--broker-pid` bound to this wrapper,
/// mirroring the SoT parent-death wrapper, then waits for the child.
fn wrapper_parent() {
  let args = user_args();
  assert!(args.len() >= 2, "wrapper-parent needs program and arguments");
  let mut command = Command::new(&args[0]);
  command
    .arg("--broker-pid")
    .arg(std::process::id().to_string())
    .args(&args[1..]);
  let mut child = command.spawn().expect("spawn supervisor");
  let status = child.wait().expect("wait supervisor");
  process::exit(status.code().unwrap_or(1));
}

fn spawn_descendant() {
  let args = user_args();
  let marker = marker_path(&args);
  let child = Command::new(sibling_role("helper-sleep-forever"))
    .spawn()
    .expect("spawn descendant");
  std::fs::write(marker, child.id().to_string()).expect("record descendant pid");
}

/// The fixed helper contract: argv is `--config cfg --outer-mount-fd N
/// --outer-user-fd N --operator-uid euid --operator-gid egid`; the namespace
/// fds must be live descriptors.
fn assert_helper_contract() {
  use std::os::unix::fs::MetadataExt as _;
  let args = user_args();
  assert_eq!(
    args.first().map(String::as_str),
    Some("--config"),
    "helper argv must start with --config: {args:?}"
  );
  for flag in ["--outer-mount-fd", "--outer-user-fd"] {
    let fd = helper_fd(&args, flag);
    match std::fs::metadata(format!("/proc/self/fd/{fd}")) {
      Ok(metadata) if metadata.mode() != 0 => {}
      result => {
        eprintln!("sot-supervisor-fixtures: {flag} fd {fd} is not live: {result:?}");
        process::exit(1);
      }
    }
  }
}

fn helper_fd(args: &[String], flag: &str) -> i32 {
  let position = args
    .iter()
    .position(|argument| argument == flag)
    .unwrap_or_else(|| panic!("helper argv contains {flag}: {args:?}"));
  args[position + 1]
    .parse()
    .unwrap_or_else(|_| panic!("helper {flag} value is numeric: {args:?}"))
}

/// Signal numbers without libc in this binary: keep the two we need here.
mod libc_signal {
  pub(super) const SIGTERM: i32 = 15;
}
