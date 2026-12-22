//! Process-level ports of `tests/test_public_session_supervisor.py`.
//!
//! Each case drives the real `public-session-supervisor` binary with the
//! `sot-supervisor-fixtures` roles standing in for the SoT suite's
//! `fake-unshare.py`, `fake-helper.py`, and wrapper scripts. Signal, timing,
//! exit-code, and stream assertions follow the Python cases exactly.

use std::{
  io::Read,
  os::unix::fs::PermissionsExt,
  path::PathBuf,
  process::{
    Child,
    ChildStdin,
    Command,
    Stdio,
  },
  sync::{
    atomic::{
      AtomicUsize,
      Ordering,
    },
    Arc,
    Mutex,
  },
  thread::{
    self,
    JoinHandle,
  },
  time::{
    Duration,
    Instant,
  },
};

const READY_LINE: &[u8] = b"{\"ready\":true}\n";
const OK_LINE: &[u8] = b"{\"ok\":true}\n";
const STARTED_LINE: &[u8] = b"{\"started\":true}\n";
const ATTESTED_CLEANUP_EXIT: i32 = 74;
const STDERR_CAPTURE_LIMIT: usize = 64 * 1024;
const FRAME_LIMIT: usize = 8 * 1024 * 1024;

const ROLES: &[&str] = &[
  "fake-unshare",
  "fake-python",
  "helper-echo",
  "helper-sleep6",
  "helper-eof-ready-sleep60",
  "helper-term-ready-sleep60",
  "helper-eof-drain",
  "helper-exit3",
  "helper-exit74",
  "helper-adopt-parent",
  "helper-adopt-orphan",
  "helper-stderr-flood",
  "helper-descendant-hold-stdio",
  "helper-descendant-ready-sleep60",
  "helper-ready-sleep60",
  "helper-ok-drain",
  "helper-oversize-frame",
  "helper-sleep-forever",
  "wrapper-parent",
];

static NEXT_FIXTURE: AtomicUsize = AtomicUsize::new(0);

struct Fixture {
  root: PathBuf,
  config: PathBuf,
}

impl Fixture {
  fn new(tag: &str) -> Self {
    let serial = NEXT_FIXTURE.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!(
      "supervisor process {} {serial}-{tag}",
      std::process::id()
    ));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(&root).expect("create fixture root");
    let config = root.join("config.json");
    std::fs::write(&config, "{}\n").expect("write fixture config");
    std::fs::set_permissions(&config, std::fs::Permissions::from_mode(0o600)).expect("secure config");
    let fixture_bin = PathBuf::from(env!("CARGO_BIN_EXE_sot-supervisor-fixtures"));
    for role in ROLES {
      std::fs::hard_link(&fixture_bin, root.join(role))
        .or_else(|_| std::fs::copy(&fixture_bin, root.join(role)).map(|_| ()))
        .expect("install fixture role");
    }
    Self { root, config }
  }

  fn role(&self, name: &str) -> PathBuf {
    self.root.join(name)
  }

  fn marker(&self) -> i32 {
    let marker = self.root.join("descendant.pid");
    let deadline = Instant::now() + Duration::from_secs(2);
    while Instant::now() < deadline {
      if marker.exists() {
        break;
      }
      thread::sleep(Duration::from_millis(10));
    }
    std::fs::read_to_string(&marker)
      .expect("descendant marker")
      .trim()
      .parse()
      .expect("descendant marker is a pid")
  }
}

impl Drop for Fixture {
  fn drop(&mut self) {
    let _ = std::fs::remove_dir_all(&self.root);
  }
}

fn supervisor_bin() -> PathBuf {
  PathBuf::from(env!("CARGO_BIN_EXE_public-session-supervisor"))
}

/// A background reader owning one output stream; tests poll its shared
/// buffer for lines or wait for EOF without losing buffered bytes.
struct Pump {
  bytes: Arc<Mutex<Vec<u8>>>,
  reader: JoinHandle<()>,
}

fn pump(stream: impl Read + Send + 'static) -> Pump {
  let bytes = Arc::new(Mutex::new(Vec::new()));
  let target = Arc::clone(&bytes);
  let reader = thread::spawn(move || {
    let mut stream = stream;
    let mut buffer = [0_u8; 4096];
    loop {
      match stream.read(&mut buffer) {
        Ok(0) | Err(_) => break,
        Ok(count) => target.lock().expect("pump lock").extend_from_slice(&buffer[..count]),
      }
    }
  });
  Pump { bytes, reader }
}

impl Pump {
  fn snapshot(&self) -> Vec<u8> {
    self.bytes.lock().expect("pump lock").clone()
  }

  /// Reads a line the way `readline()` does: returns it and removes it from
  /// the buffer so later collection sees only the remaining bytes.
  fn wait_line(&self, seconds: f64) -> Vec<u8> {
    let deadline = Instant::now() + Duration::from_secs_f64(seconds);
    loop {
      {
        let mut bytes = self.bytes.lock().expect("pump lock");
        if let Some(position) = bytes.iter().position(|byte| *byte == b'\n') {
          return bytes.drain(..=position).collect();
        }
      }
      assert!(Instant::now() < deadline, "no stream line within {seconds}s");
      thread::sleep(Duration::from_millis(10));
    }
  }

  fn finish(self) -> Vec<u8> {
    let Pump { bytes, reader } = self;
    reader.join().expect("join pump");
    bytes.lock().expect("pump lock").clone()
  }
}

#[derive(Default)]
struct SpawnOptions<'a> {
  attest_cleanup: bool,
  ignore_sigchld: bool,
  broker_pid: Option<i32>,
  runtime_python: Option<&'a str>,
  new_session: bool,
}

struct Session {
  child: Child,
  stdin: Option<ChildStdin>,
  stdout: Pump,
  stderr: Pump,
}

fn spawn(fixture: &Fixture, helper: &str, options: SpawnOptions<'_>) -> Session {
  let mut command = Command::new(supervisor_bin());
  if let Some(pid) = options.broker_pid {
    command.arg("--broker-pid").arg(pid.to_string());
  }
  command
    .arg("--unshare")
    .arg(fixture.role("fake-unshare"))
    .arg("--runtime-python")
    .arg(
      options
        .runtime_python
        .map(str::to_owned)
        .unwrap_or_else(|| fixture.role("fake-python").to_string_lossy().into_owned()),
    )
    .arg("--helper")
    .arg(fixture.role(helper))
    .arg("--config")
    .arg(&fixture.config)
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
  if options.attest_cleanup {
    command.arg("--attest-cleanup");
  }
  let preexec = syscalls::Preexec {
    setsid: options.new_session,
    pdeathsig: None,
    expected_parent: None,
    ignore_sigchld: options.ignore_sigchld,
  };
  let mut child = syscalls::spawn_preexec(&mut command, &preexec).expect("spawn supervisor");
  Session {
    stdin: child.stdin.take(),
    stdout: pump(child.stdout.take().expect("stdout")),
    stderr: pump(child.stderr.take().expect("stderr")),
    child,
  }
}

fn wait_with_timeout(child: &mut Child, seconds: f64) -> std::process::ExitStatus {
  let pid = child.id();
  let deadline = Instant::now() + Duration::from_secs_f64(seconds);
  loop {
    match child.try_wait().expect("probe supervisor") {
      Some(status) => return status,
      None => {
        if Instant::now() >= deadline {
          let _ = syscalls::signal_process(pid as i32, 9);
          let status = child.wait().expect("reap after timeout");
          panic!("supervisor did not exit within {seconds}s: {status:?}");
        }
        thread::sleep(Duration::from_millis(20));
      }
    }
  }
}

fn collect(session: Session, seconds: f64) -> (std::process::ExitStatus, Vec<u8>, Vec<u8>) {
  let Session { mut child, stdin, stdout, stderr } = session;
  drop(stdin);
  let status = wait_with_timeout(&mut child, seconds);
  (status, stdout.finish(), stderr.finish())
}

fn assert_gone_within(pid: i32, seconds: f64, context: &str) {
  let deadline = Instant::now() + Duration::from_secs_f64(seconds);
  while Instant::now() < deadline {
    if std::fs::metadata(format!("/proc/{pid}")).is_err() {
      return;
    }
    thread::sleep(Duration::from_millis(20));
  }
  panic!("{context}: process {pid} remained alive");
}

fn test_process() -> i32 {
  std::process::id() as i32
}

#[test]
fn fixed_argv_namespace_descriptors_and_mcp_lines() {
  let fixture = Fixture::new("fixed-argv");
  let mut session = spawn(
    &fixture,
    "helper-echo",
    SpawnOptions {
      broker_pid: Some(test_process()),
      new_session: true,
      ..SpawnOptions::default()
    },
  );
  let mut stdin = session.stdin.take().expect("stdin");
  std::io::Write::write_all(&mut stdin, b"{\"jsonrpc\":\"2.0\",\"id\":1}\n").expect("write frame");
  drop(stdin);
  let (status, stdout, stderr) = collect(session, 8.0);
  assert!(status.success(), "supervisor exit: {status:?} {stderr:?}");
  assert_eq!(stdout, b"{\"jsonrpc\":\"2.0\",\"id\":1}\n");
}

#[test]
fn response_after_input_eof_can_exceed_five_seconds() {
  let fixture = Fixture::new("eof-response");
  let mut session = spawn(
    &fixture,
    "helper-sleep6",
    SpawnOptions {
      broker_pid: Some(test_process()),
      new_session: true,
      ..SpawnOptions::default()
    },
  );
  let mut stdin = session.stdin.take().expect("stdin");
  std::io::Write::write_all(&mut stdin, b"{}\n").expect("write frame");
  drop(stdin);
  let (status, stdout, stderr) = collect(session, 12.0);
  assert!(status.success(), "supervisor exit: {status:?} {stderr:?}");
  assert_eq!(stdout, b"{\"ok\":true}\n");
}

#[test]
fn signal_after_input_eof_still_stops_helper_promptly() {
  let fixture = Fixture::new("signal-after-eof");
  let mut session = spawn(
    &fixture,
    "helper-eof-ready-sleep60",
    SpawnOptions {
      broker_pid: Some(test_process()),
      new_session: true,
      ..SpawnOptions::default()
    },
  );
  drop(session.stdin.take());
  assert_eq!(session.stdout.wait_line(8.0), READY_LINE);
  syscalls::signal_process(session.child.id() as i32, 15).expect("SIGTERM supervisor");
  let (status, _, _) = collect(session, 5.0);
  assert_ne!(status.code(), Some(0), "supervisor must stop after signal");
}

#[test]
fn signal_escalates_when_helper_ignores_sigterm() {
  let fixture = Fixture::new("term-escalation");
  let mut session = spawn(
    &fixture,
    "helper-term-ready-sleep60",
    SpawnOptions {
      attest_cleanup: true,
      broker_pid: Some(test_process()),
      new_session: true,
      ..SpawnOptions::default()
    },
  );
  drop(session.stdin.take());
  assert_eq!(session.stdout.wait_line(8.0), READY_LINE);
  syscalls::signal_process(session.child.id() as i32, 15).expect("SIGTERM supervisor");
  let (status, _, _) = collect(session, 5.0);
  assert_ne!(status.code(), Some(0), "supervisor must stop after escalation");
  assert_ne!(
    status.code(),
    Some(ATTESTED_CLEANUP_EXIT),
    "escalated cleanup cannot be attested"
  );
}

#[test]
fn attests_a_normal_eof_exit() {
  let fixture = Fixture::new("attest-eof");
  let mut session = spawn(
    &fixture,
    "helper-eof-drain",
    SpawnOptions {
      attest_cleanup: true,
      broker_pid: Some(test_process()),
      new_session: true,
      ..SpawnOptions::default()
    },
  );
  drop(session.stdin.take());
  let (status, _, stderr) = collect(session, 8.0);
  assert_eq!(status.code(), Some(ATTESTED_CLEANUP_EXIT), "stderr: {stderr:?}");
}

#[test]
fn failed_helper_can_attest_reaped_descendants() {
  let fixture = Fixture::new("attest-failed-helper");
  let mut session = spawn(
    &fixture,
    "helper-exit3",
    SpawnOptions {
      attest_cleanup: true,
      broker_pid: Some(test_process()),
      new_session: true,
      ..SpawnOptions::default()
    },
  );
  drop(session.stdin.take());
  let (status, _, stderr) = collect(session, 8.0);
  assert_eq!(status.code(), Some(ATTESTED_CLEANUP_EXIT), "stderr: {stderr:?}");
  assert!(
    String::from_utf8_lossy(&stderr).contains("helper exited unsuccessfully (3)"),
    "stderr: {stderr:?}"
  );
}

#[test]
fn attestation_waits_for_an_adopted_child_with_closed_stdio() {
  let fixture = Fixture::new("attest-adopted");
  let mut session = spawn(
    &fixture,
    "helper-adopt-parent",
    SpawnOptions {
      attest_cleanup: true,
      broker_pid: Some(test_process()),
      new_session: true,
      ..SpawnOptions::default()
    },
  );
  drop(session.stdin.take());
  let (status, _, stderr) = collect(session, 8.0);
  assert_eq!(status.code(), Some(ATTESTED_CLEANUP_EXIT), "stderr: {stderr:?}");
  assert!(
    fixture.root.join("descendant.pid").is_file(),
    "adopted orphan must reach its marker before attestation"
  );
}

#[test]
fn a_helper_exit_code_cannot_attest_supervisor_cleanup() {
  let fixture = Fixture::new("exit74-not-attested");
  let mut session = spawn(
    &fixture,
    "helper-exit74",
    SpawnOptions {
      attest_cleanup: true,
      broker_pid: Some(test_process()),
      new_session: true,
      ..SpawnOptions::default()
    },
  );
  drop(session.stdin.take());
  let (status, _, _) = collect(session, 8.0);
  assert_eq!(status.code(), Some(1), "helper exit 74 cannot attest cleanup");
}

#[test]
fn setup_errors_do_not_block_on_nonreading_broker_stderr() {
  let fixture = Fixture::new("setup-error");
  let long_runtime = format!("/tmp/{}", "x".repeat(5000));
  let mut session = spawn(
    &fixture,
    "helper-eof-drain",
    SpawnOptions {
      broker_pid: None,
      runtime_python: Some(&long_runtime),
      new_session: false,
      ..SpawnOptions::default()
    },
  );
  let Session { mut child, stdin, stdout, stderr } = session;
  drop(stdin);
  let status = wait_with_timeout(&mut child, 2.0);
  assert_ne!(status.code(), Some(0), "setup must fail closed");
  let stderr_bytes = stderr.finish();
  assert!(stderr_bytes.len() <= 2048, "stderr capped at 2048: {}", stderr_bytes.len());
  assert!(stdout.finish().is_empty(), "stdout must stay empty");
}

#[test]
fn stderr_is_drained_and_capture_is_capped() {
  let fixture = Fixture::new("stderr-capped");
  let mut session = spawn(
    &fixture,
    "helper-stderr-flood",
    SpawnOptions {
      broker_pid: Some(test_process()),
      new_session: true,
      ..SpawnOptions::default()
    },
  );
  drop(session.stdin.take());
  let (status, stdout, stderr) = collect(session, 8.0);
  assert!(status.success(), "supervisor exit: {status:?} {stderr:?}");
  assert_eq!(stdout, OK_LINE);
  assert_eq!(stderr.len(), STDERR_CAPTURE_LIMIT, "capture exactly the cap");
}

#[test]
fn nonreading_stderr_client_cannot_block_supervisor_exit() {
  let fixture = Fixture::new("stderr-nonreading");
  let mut session = spawn(
    &fixture,
    "helper-stderr-flood",
    SpawnOptions {
      broker_pid: Some(test_process()),
      new_session: true,
      ..SpawnOptions::default()
    },
  );
  drop(session.stdin.take());
  assert_eq!(session.stdout.wait_line(8.0), OK_LINE);
  let status = wait_with_timeout(&mut session.child, 3.0);
  assert_eq!(status.code(), Some(0), "supervisor must exit without a stderr reader");
  let stderr_bytes = session.stderr.finish();
  assert!(
    stderr_bytes.len() <= STDERR_CAPTURE_LIMIT,
    "stderr: {} bytes",
    stderr_bytes.len()
  );
}

#[test]
fn exited_leader_does_not_leave_descendant_holding_stdio() {
  let fixture = Fixture::new("leader-exit");
  let mut session = spawn(
    &fixture,
    "helper-descendant-hold-stdio",
    SpawnOptions {
      broker_pid: Some(test_process()),
      new_session: true,
      ..SpawnOptions::default()
    },
  );
  drop(session.stdin.take());
  let (status, stdout, stderr) = collect(session, 8.0);
  assert!(status.success(), "supervisor exit: {status:?} {stderr:?}");
  assert_eq!(stdout, STARTED_LINE);
  assert_gone_within(fixture.marker(), 2.0, "descendant holding stdio");
}

#[test]
fn ignored_sigchld_is_reset_before_child_spawn() {
  let fixture = Fixture::new("sigchld-reset");
  let mut session = spawn(
    &fixture,
    "helper-ok-drain",
    SpawnOptions {
      ignore_sigchld: true,
      broker_pid: Some(test_process()),
      new_session: true,
      ..SpawnOptions::default()
    },
  );
  drop(session.stdin.take());
  let (status, stdout, stderr) = collect(session, 8.0);
  assert!(status.success(), "supervisor exit: {status:?} {stderr:?}");
  assert_eq!(stdout, OK_LINE);
}

#[test]
fn supervisor_signal_stops_its_owned_group() {
  let fixture = Fixture::new("signal-group");
  let mut session = spawn(
    &fixture,
    "helper-descendant-ready-sleep60",
    SpawnOptions {
      broker_pid: Some(test_process()),
      new_session: true,
      ..SpawnOptions::default()
    },
  );
  drop(session.stdin.take());
  assert_eq!(session.stdout.wait_line(8.0), READY_LINE);
  let child_pid = fixture.marker();
  syscalls::signal_process(session.child.id() as i32, 15).expect("SIGTERM supervisor");
  let (status, stdout, stderr) = collect(session, 6.0);
  assert_ne!(status.code(), Some(0), "supervisor must stop on signal");
  assert!(stdout.len() <= 1, "stdout after signal: {stdout:?}");
  assert!(stderr.len() <= STDERR_CAPTURE_LIMIT + 256, "stderr: {} bytes", stderr.len());
  assert_gone_within(child_pid, 2.0, "descendant of signaled group");
}

#[test]
fn broker_parent_death_stops_supervisor_and_owned_group() {
  let fixture = Fixture::new("parent-death");
  let mut command = Command::new(fixture.role("wrapper-parent"));
  command
    .arg(supervisor_bin())
    .arg("--unshare")
    .arg(fixture.role("fake-unshare"))
    .arg("--runtime-python")
    .arg(fixture.role("fake-python"))
    .arg("--helper")
    .arg(fixture.role("helper-descendant-ready-sleep60"))
    .arg("--config")
    .arg(&fixture.config)
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
  let preexec = syscalls::Preexec {
    setsid: true,
    pdeathsig: None,
    expected_parent: None,
    ignore_sigchld: false,
  };
  let mut wrapper = syscalls::spawn_preexec(&mut command, &preexec).expect("spawn wrapper");
  drop(wrapper.stdin.take());
  let stdout = pump(wrapper.stdout.take().expect("wrapper stdout"));
  let stderr = pump(wrapper.stderr.take().expect("wrapper stderr"));
  assert_eq!(stdout.wait_line(6.0), READY_LINE);
  let child_pid = fixture.marker();
  syscalls::signal_process(wrapper.id() as i32, 9).expect("SIGKILL wrapper");
  let status = wait_with_timeout(&mut wrapper, 6.0);
  assert_eq!(status.code(), None, "wrapper dies by SIGKILL");
  assert_gone_within(child_pid, 2.0, "descendant after broker parent-death");
  let stderr_bytes = stderr.finish();
  assert!(
    stderr_bytes.len() <= STDERR_CAPTURE_LIMIT + 256,
    "stderr: {} bytes",
    stderr_bytes.len()
  );
  assert!(stdout.finish().is_empty(), "supervisor stdout must stay quiet");
}

#[test]
fn spawning_thread_exit_stops_supervisor_while_parent_lives() {
  let fixture = Fixture::new("thread-exit");
  let slot: Arc<Mutex<Option<Child>>> = Arc::new(Mutex::new(None));
  let thread_slot = Arc::clone(&slot);
  let root = fixture.root.clone();
  let config = fixture.config.clone();
  let launcher = thread::spawn(move || {
    let mut command = Command::new(supervisor_bin());
    command
      .arg("--broker-pid")
      .arg(std::process::id().to_string())
      .arg("--unshare")
      .arg(root.join("fake-unshare"))
      .arg("--runtime-python")
      .arg(root.join("fake-python"))
      .arg("--helper")
      .arg(root.join("helper-ready-sleep60"))
      .arg("--config")
      .arg(config)
      .stdin(Stdio::piped())
      .stdout(Stdio::piped())
      .stderr(Stdio::piped());
    let preexec = syscalls::Preexec {
      setsid: false,
      pdeathsig: None,
      expected_parent: None,
      ignore_sigchld: false,
    };
    let mut child = syscalls::spawn_preexec(&mut command, &preexec).expect("spawn supervisor");
    let stdout = pump(child.stdout.take().expect("stdout"));
    assert_eq!(stdout.wait_line(8.0), READY_LINE);
    *thread_slot.lock().expect("slot") = Some(child);
  });
  launcher.join().expect("launch thread completes and exits");
  let mut child = slot.lock().expect("slot").take().expect("supervisor child");
  let status = wait_with_timeout(&mut child, 5.0);
  assert_ne!(
    status.code(),
    Some(0),
    "supervisor must stop when its spawning thread exits"
  );
}

#[test]
fn oversized_mcp_frame_fails_closed() {
  let fixture = Fixture::new("oversize-frame");
  let mut session = spawn(
    &fixture,
    "helper-oversize-frame",
    SpawnOptions {
      broker_pid: Some(test_process()),
      new_session: true,
      ..SpawnOptions::default()
    },
  );
  drop(session.stdin.take());
  let (status, stdout, stderr) = collect(session, 8.0);
  assert_ne!(status.code(), Some(0), "oversize frame must fail closed");
  assert!(stdout.len() <= FRAME_LIMIT, "stdout: {} bytes", stdout.len());
  assert!(
    String::from_utf8_lossy(&stderr).contains("frame exceeds"),
    "stderr: {stderr:?}"
  );
}
