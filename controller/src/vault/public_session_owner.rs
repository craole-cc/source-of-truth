//! Owns an unrouted Linux public-session supervisor process.
//!
//! The caller supplies the executable paths. This module does not authenticate their provenance or establish
//! descendant containment. The worker reaps its direct child and checks the supervisor's reserved cleanup status.
//! An abnormal exit, a forced stop, or a missing attestation leaves workload cleanup unconfirmed.

use crate::__internal::prelude::*;

const STDERR_LIMIT: usize = 64 * 1024;
const POLL_INTERVAL: Duration = Duration::from_millis(20);
const EOF_GRACE: Duration = Duration::from_secs(2);
const SESSION_EOF_GRACE: Duration = Duration::from_secs(8);
// The supervisor needs its own TERM grace, group cleanup and diagnostic flush.
const TERM_GRACE: Duration = Duration::from_secs(6);
const KILL_POLL: Duration = Duration::from_secs(1);
const ATTESTED_CLEANUP_EXIT: i32 = 74;

pub(super) struct SupervisorInputs {
  pub(super) supervisor: PathBuf,
  pub(super) unshare: PathBuf,
  pub(super) runtime_python: PathBuf,
  pub(super) helper: PathBuf,
  pub(super) config: PathBuf,
}

pub(super) struct SupervisorPipes {
  pub(super) stdin: ProcessChildStdin,
  pub(super) stdout: ProcessChildStdout,
}

pub(super) struct SupervisorOwner {
  stop: SyncSender<()>,
  complete: Receiver<SupervisorCleanupOutcome>,
  cached_complete: Option<SupervisorCleanupOutcome>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) enum ReapStatus {
  NoChild,
  /// The direct supervisor was reaped and positively attested its owned workload cleanup.
  Reaped,
  Unconfirmed,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct SupervisorCleanupOutcome {
  pub(super) reap_status: ReapStatus,
  pub(super) diagnostics: Option<String>,
}

impl SupervisorCleanupOutcome {
  fn no_child(diagnostics: impl Into<Option<String>>) -> Self {
    Self {
      reap_status: ReapStatus::NoChild,
      diagnostics: diagnostics.into(),
    }
  }

  fn child(attested: bool, diagnostics: impl Into<Option<String>>) -> Self {
    Self {
      reap_status: if attested {
        ReapStatus::Reaped
      } else {
        ReapStatus::Unconfirmed
      },
      diagnostics: diagnostics.into(),
    }
  }

  fn exited(status: ExitStatus, diagnostic: Option<String>) -> Self {
    if status.code() == Some(ATTESTED_CLEANUP_EXIT) {
      Self::child(true, diagnostic)
    } else {
      let detail = format!("supervisor exited without workload cleanup attestation ({status})");
      Self::child(
        false,
        Some(diagnostic.map_or_else(|| detail.clone(), |message| format!("{message}; {detail}"))),
      )
    }
  }
}

pub(super) struct SupervisorStart {
  pub(super) owner: SupervisorOwner,
  pub(super) result: StdResult<SupervisorPipes, String>,
}

struct Handoff {
  pipes: SupervisorPipes,
  adopted: SyncSender<()>,
  confirmed: Receiver<()>,
}

impl SupervisorOwner {
  /// Spawns with a fixed argv and transfers the pipes only after the caller can adopt the process.
  pub(super) fn start(inputs: SupervisorInputs, deadline: Instant) -> SupervisorStart {
    let (stop_sender, stop_receiver) = sync_channel(1);
    let (complete_sender, complete_receiver) = sync_channel(1);
    let owner = Self {
      stop: stop_sender,
      complete: complete_receiver,
      cached_complete: None,
    };
    macro_rules! fail {
      ($error:expr) => {{
        let error: String = $error;
        let _ = complete_sender.send(SupervisorCleanupOutcome::no_child(Some(error.clone())));
        SupervisorStart {
          owner,
          result: Err(error),
        }
      }};
    }
    for (label, path) in [
      ("supervisor", &inputs.supervisor),
      ("unshare", &inputs.unshare),
      ("runtime Python", &inputs.runtime_python),
      ("helper", &inputs.helper),
      ("config", &inputs.config),
    ] {
      if !path.is_absolute() {
        return fail!(format!("public session {label} path must be absolute"));
      }
    }
    if Instant::now() >= deadline {
      return fail!("public supervisor start deadline elapsed".into());
    }

    let command = fixed_command(inputs);
    let (handoff_sender, handoff_receiver) = sync_channel(1);
    thread::spawn(move || {
      supervise_child(command, deadline, &handoff_sender, &stop_receiver, &complete_sender);
    });

    let remaining = deadline.saturating_duration_since(Instant::now());
    let handoff = match handoff_receiver.recv_timeout(remaining) {
      Ok(Ok(handoff)) => handoff,
      Ok(Err(error)) => {
        return SupervisorStart {
          owner,
          result: Err(error),
        };
      }
      Err(_) => {
        owner.request_stop();
        return SupervisorStart {
          owner,
          result: Err("public supervisor spawn or adoption timed out".into()),
        };
      }
    };
    if Instant::now() >= deadline || handoff.adopted.send(()).is_err() {
      owner.request_stop();
      return SupervisorStart {
        owner,
        result: Err("public supervisor could not be adopted before the deadline".into()),
      };
    }
    if handoff
      .confirmed
      .recv_timeout(deadline.saturating_duration_since(Instant::now()))
      .is_err()
    {
      owner.request_stop();
      return SupervisorStart {
        owner,
        result: Err("public supervisor adoption was not confirmed before the deadline".into()),
      };
    }
    if Instant::now() >= deadline {
      owner.request_stop();
      return SupervisorStart {
        owner,
        result: Err("public supervisor adoption confirmation arrived after the deadline".into()),
      };
    }
    SupervisorStart {
      owner,
      result: Ok(handoff.pipes),
    }
  }

  /// Requests shutdown and waits only until the supplied deadline for the worker's reap signal.
  pub(super) fn stop_before(&mut self, deadline: Instant) -> StdResult<SupervisorCleanupOutcome, String> {
    self.request_stop();
    if let Some(outcome) = self.cached_complete.as_ref() {
      return Ok(outcome.clone());
    }
    match self
      .complete
      .recv_timeout(deadline.saturating_duration_since(Instant::now()))
    {
      Ok(outcome) => {
        self.cached_complete = Some(outcome.clone());
        Ok(outcome)
      }
      Err(RecvTimeoutError::Timeout) => Err("public supervisor did not finish before teardown deadline".into()),
      Err(RecvTimeoutError::Disconnected) => {
        let outcome = SupervisorCleanupOutcome::child(
          false,
          Some("supervisor owner worker disconnected before confirming reap".into()),
        );
        self.cached_complete = Some(outcome.clone());
        Ok(outcome)
      }
    }
  }

  pub(super) fn request_stop(&self) {
    let _ = self.stop.try_send(());
  }
}

impl Drop for SupervisorOwner {
  fn drop(&mut self) {
    let _ = self.stop.try_send(());
  }
}

fn fixed_command(inputs: SupervisorInputs) -> Command {
  let runtime_dir = inputs
    .runtime_python
    .parent()
    .expect("absolute runtime path has a parent")
    .to_path_buf();
  let mut command = Command::new(&inputs.runtime_python);
  command
    .arg(inputs.supervisor)
    .args(["--broker-pid", &id().to_string(), "--unshare"])
    .arg(inputs.unshare)
    .arg("--runtime-python")
    .arg(&inputs.runtime_python)
    .arg("--helper")
    .arg(inputs.helper)
    .arg("--config")
    .arg(inputs.config)
    .arg("--attest-cleanup")
    .env_clear()
    .env("PATH", runtime_dir)
    .env("LANG", "C")
    .env("LC_ALL", "C")
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped());
  command
}

fn supervise_child(
  mut command: Command,
  deadline: Instant,
  handoff: &SyncSender<StdResult<Handoff, String>>,
  stop: &Receiver<()>,
  complete: &SyncSender<SupervisorCleanupOutcome>,
) {
  if Instant::now() >= deadline {
    let error = "supervisor spawn deadline elapsed".to_owned();
    let _ = handoff.send(Err(error.clone()));
    let _ = complete.send(SupervisorCleanupOutcome::no_child(Some(error)));
    return;
  }
  let mut child = match command.spawn() {
    Ok(child) => child,
    Err(error) => {
      let error = format!("supervisor spawn failed: {error}");
      let _ = handoff.send(Err(error.clone()));
      let _ = complete.send(SupervisorCleanupOutcome::no_child(Some(error)));
      return;
    }
  };
  let Some(stderr) = child.stderr.take() else {
    let cleanup = terminate_and_reap(&mut child, None);
    let error = startup_error("supervisor stderr pipe unavailable", &cleanup);
    let _ = handoff.send(Err(error));
    let _ = complete.send(cleanup_outcome(
      cleanup,
      Some("supervisor stderr pipe unavailable".into()),
    ));
    return;
  };
  let Ok(flags) = fcntl_getfl(&stderr) else {
    let cleanup = close_stderr_and_reap(&mut child, stderr);
    let error = startup_error("could not inspect supervisor stderr flags", &cleanup);
    let _ = handoff.send(Err(error));
    let _ = complete.send(cleanup_outcome(
      cleanup,
      Some("could not inspect supervisor stderr flags".into()),
    ));
    return;
  };
  if fcntl_setfl(&stderr, flags | OFlags::NONBLOCK).is_err() {
    let cleanup = close_stderr_and_reap(&mut child, stderr);
    let error = startup_error("could not enable bounded supervisor stderr drain", &cleanup);
    let _ = handoff.send(Err(error));
    let _ = complete.send(cleanup_outcome(
      cleanup,
      Some("could not enable bounded supervisor stderr drain".into()),
    ));
    return;
  }
  let Some(stdin) = child.stdin.take() else {
    let cleanup = terminate_and_reap(&mut child, Some(stderr));
    let error = startup_error("supervisor stdin pipe unavailable", &cleanup);
    let _ = handoff.send(Err(error));
    let _ = complete.send(cleanup_outcome(
      cleanup,
      Some("supervisor stdin pipe unavailable".into()),
    ));
    return;
  };
  let Some(stdout) = child.stdout.take() else {
    let cleanup = terminate_and_reap(&mut child, Some(stderr));
    let error = startup_error("supervisor stdout pipe unavailable", &cleanup);
    let _ = handoff.send(Err(error));
    let _ = complete.send(cleanup_outcome(
      cleanup,
      Some("supervisor stdout pipe unavailable".into()),
    ));
    return;
  };
  let (adopted_sender, adopted_receiver) = sync_channel(1);
  let (confirmed_sender, confirmed_receiver) = sync_channel(1);
  if handoff
    .send(Ok(Handoff {
      pipes: SupervisorPipes { stdin, stdout },
      adopted: adopted_sender,
      confirmed: confirmed_receiver,
    }))
    .is_err()
  {
    let cleanup = terminate_and_reap(&mut child, Some(stderr));
    let _ = complete.send(cleanup_outcome(
      cleanup,
      Some("supervisor handoff receiver was dropped".into()),
    ));
    return;
  }

  monitor_child(
    child,
    stderr,
    &adopted_receiver,
    &confirmed_sender,
    stop,
    complete,
    deadline,
  );
}

fn monitor_child(
  mut child: ProcessChild,
  mut stderr: ProcessChildStderr,
  adopted_receiver: &Receiver<()>,
  confirmed: &SyncSender<()>,
  stop: &Receiver<()>,
  complete: &SyncSender<SupervisorCleanupOutcome>,
  deadline: Instant,
) {
  let mut diagnostics = Vec::new();
  let adopted = loop {
    drain_stderr(&mut stderr, &mut diagnostics);
    match child.try_wait() {
      Ok(Some(status)) => {
        drain_stderr(&mut stderr, &mut diagnostics);
        let _ = complete.send(SupervisorCleanupOutcome::exited(
          status,
          Some(format!(
            "supervisor exited before adoption: {status}: {}",
            String::from_utf8_lossy(&diagnostics)
          )),
        ));
        return;
      }
      Err(error) => {
        let cleanup = terminate_and_reap(&mut child, Some(stderr));
        let _ = complete.send(cleanup_outcome(
          cleanup,
          Some(format!("supervisor wait failed: {error}")),
        ));
        return;
      }
      Ok(None) => {}
    }
    match adopted_receiver.recv_timeout(POLL_INTERVAL) {
      Ok(()) => break Instant::now() < deadline && confirmed.send(()).is_ok(),
      Err(RecvTimeoutError::Disconnected | RecvTimeoutError::Timeout) if Instant::now() >= deadline => break false,
      Err(RecvTimeoutError::Disconnected) => break false,
      Err(RecvTimeoutError::Timeout) => {}
    }
  };
  if !adopted {
    let cleanup = terminate_with_diagnostics(&mut child, Some(stderr), &mut diagnostics);
    let message = format!("supervisor adoption failed: {}", String::from_utf8_lossy(&diagnostics));
    let _ = complete.send(cleanup_outcome(cleanup, Some(message)));
    return;
  }

  loop {
    drain_stderr(&mut stderr, &mut diagnostics);
    match child.try_wait() {
      Ok(Some(status)) => {
        drain_stderr(&mut stderr, &mut diagnostics);
        let _ = complete.send(SupervisorCleanupOutcome::exited(
          status,
          Some(format!(
            "supervisor exited unexpectedly: {status}: {}",
            String::from_utf8_lossy(&diagnostics)
          )),
        ));
        return;
      }
      Err(error) => {
        let cleanup = terminate_and_reap(&mut child, Some(stderr));
        let _ = complete.send(cleanup_outcome(
          cleanup,
          Some(format!("supervisor wait failed: {error}")),
        ));
        return;
      }
      Ok(None) => {}
    }
    match stop.recv_timeout(POLL_INTERVAL) {
      Ok(()) | Err(RecvTimeoutError::Disconnected) => break,
      Err(RecvTimeoutError::Timeout) => {}
    }
  }
  let result = terminate_after_eof_grace(&mut child, Some(stderr), &mut diagnostics, SESSION_EOF_GRACE);
  let text = String::from_utf8_lossy(&diagnostics).into_owned();
  let _ = complete.send(cleanup_outcome(result, (!text.is_empty()).then_some(text)));
}

fn cleanup_outcome(cleanup: StdResult<ExitStatus, String>, diagnostic: Option<String>) -> SupervisorCleanupOutcome {
  match cleanup {
    Ok(status) => SupervisorCleanupOutcome::exited(status, diagnostic),
    Err(error) => SupervisorCleanupOutcome::child(
      false,
      Some(match diagnostic {
        Some(diagnostic) => format!("{diagnostic}; cleanup failed: {error}"),
        None => error,
      }),
    ),
  }
}

fn startup_error(message: &str, cleanup: &StdResult<ExitStatus, String>) -> String {
  match cleanup {
    Ok(_) => message.to_owned(),
    Err(error) => format!("{message}; cleanup failed: {error}"),
  }
}

fn drain_stderr(stderr: &mut ProcessChildStderr, diagnostics: &mut Vec<u8>) {
  let mut bytes = [0; 4096];
  for _ in 0..16 {
    match stderr.read(&mut bytes) {
      Ok(0) => return,
      Ok(count) => {
        let room = STDERR_LIMIT.saturating_sub(diagnostics.len());
        diagnostics.extend_from_slice(&bytes[..count.min(room)]);
      }
      Err(error) if error.kind() == ErrorKind::WouldBlock => return,
      Err(_) => return,
    }
  }
}

fn terminate_and_reap(
  child: &mut ProcessChild,
  mut stderr: Option<ProcessChildStderr>,
) -> StdResult<ExitStatus, String> {
  terminate_with_diagnostics(child, stderr.take(), &mut Vec::new())
}

fn close_stderr_and_reap(child: &mut ProcessChild, stderr: ProcessChildStderr) -> StdResult<ExitStatus, String> {
  // Its flags are unknown, so reading this pipe could block cleanup indefinitely.
  drop(stderr);
  terminate_and_reap(child, None)
}

fn terminate_with_diagnostics(
  child: &mut ProcessChild,
  stderr: Option<ProcessChildStderr>,
  diagnostics: &mut Vec<u8>,
) -> StdResult<ExitStatus, String> {
  terminate_after_eof_grace(child, stderr, diagnostics, EOF_GRACE)
}

fn terminate_after_eof_grace(
  child: &mut ProcessChild,
  mut stderr: Option<ProcessChildStderr>,
  diagnostics: &mut Vec<u8>,
  eof_grace: Duration,
) -> StdResult<ExitStatus, String> {
  child.stdin.take();
  let eof_deadline = Instant::now() + eof_grace;
  while Instant::now() < eof_deadline {
    if let Some(status) = retry_wait(child)? {
      if let Some(stderr) = stderr.as_mut() {
        drain_stderr(stderr, diagnostics);
      }
      return Ok(status);
    }
    if let Some(stderr) = stderr.as_mut() {
      drain_stderr(stderr, diagnostics);
    }
    thread::sleep(POLL_INTERVAL);
  }
  if retry_wait(child)?.is_none() {
    if let Some(pid) = Pid::from_raw(child.id().cast_signed()) {
      let _ = kill_process(pid, Signal::TERM);
    }
    let term_deadline = Instant::now() + TERM_GRACE;
    while Instant::now() < term_deadline {
      if let Some(status) = retry_wait(child)? {
        if let Some(stderr) = stderr.as_mut() {
          drain_stderr(stderr, diagnostics);
        }
        return Ok(status);
      }
      if let Some(stderr) = stderr.as_mut() {
        drain_stderr(stderr, diagnostics);
      }
      thread::sleep(POLL_INTERVAL);
    }
    if retry_wait(child)?.is_none() {
      child
        .kill()
        .map_err(|error| format!("supervisor kill failed: {error}"))?;
      let kill_deadline = Instant::now() + KILL_POLL;
      while Instant::now() < kill_deadline {
        if let Some(status) = retry_wait(child)? {
          if let Some(stderr) = stderr.as_mut() {
            drain_stderr(stderr, diagnostics);
          }
          return Ok(status);
        }
        thread::sleep(POLL_INTERVAL);
      }
    }
  }
  if let Some(status) = retry_wait(child)? {
    if let Some(stderr) = stderr.as_mut() {
      drain_stderr(stderr, diagnostics);
    }
    Ok(status)
  } else {
    Err("supervisor could not be reaped before teardown deadline".into())
  }
}

fn retry_wait(child: &mut ProcessChild) -> StdResult<Option<ExitStatus>, String> {
  let deadline = Instant::now() + Duration::from_secs(1);
  loop {
    match child.try_wait() {
      Ok(status) => return Ok(status),
      Err(error) if Instant::now() >= deadline => return Err(format!("supervisor wait failed: {error}")),
      Err(_) => thread::sleep(POLL_INTERVAL),
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn expired_deadline_does_not_spawn() {
    let start = SupervisorOwner::start(inputs(PathBuf::from("/bin/true")), Instant::now());
    assert!(start.result.is_err());
    let mut owner = start.owner;
    assert_eq!(
      owner
        .stop_before(Instant::now() + Duration::from_secs(1))
        .expect("completion")
        .reap_status,
      ReapStatus::NoChild
    );
  }

  #[test]
  fn invalid_configuration_preserves_completed_owner() {
    let start = SupervisorOwner::start(
      inputs(PathBuf::from("relative-python")),
      Instant::now() + Duration::from_secs(1),
    );
    assert!(start.result.as_ref().is_err_and(|error| error.contains("absolute")));
    let mut owner = start.owner;
    assert_eq!(
      owner
        .stop_before(Instant::now() + Duration::from_secs(1))
        .expect("completion")
        .reap_status,
      ReapStatus::NoChild
    );
  }

  #[test]
  fn teardown_timeout_keeps_owner_available_for_retry() {
    let (stop, _stop_receiver) = sync_channel(1);
    let (complete_sender, complete) = sync_channel(1);
    let mut owner = SupervisorOwner {
      stop,
      complete,
      cached_complete: None,
    };
    assert!(owner.stop_before(Instant::now()).is_err());
    let outcome = SupervisorCleanupOutcome::child(true, Some("reaped".into()));
    complete_sender.send(outcome.clone()).expect("send completion");
    assert_eq!(
      owner.stop_before(Instant::now() + Duration::from_secs(1)),
      Ok(outcome.clone())
    );
    assert_eq!(owner.stop_before(Instant::now() + Duration::from_secs(1)), Ok(outcome));
  }

  #[test]
  fn cleanup_failure_is_distinct_from_runtime_diagnostic() {
    let (stop, _stop_receiver) = sync_channel(1);
    let (complete_sender, complete) = sync_channel(1);
    let mut owner = SupervisorOwner {
      stop,
      complete,
      cached_complete: None,
    };
    let outcome = SupervisorCleanupOutcome::child(false, Some("server exited; wait failed".into()));
    complete_sender.send(outcome.clone()).expect("send completion");
    let result = owner
      .stop_before(Instant::now() + Duration::from_secs(1))
      .expect("completion");
    assert_eq!(result.reap_status, ReapStatus::Unconfirmed);
    assert_eq!(result.diagnostics.as_deref(), Some("server exited; wait failed"));
    assert_eq!(owner.stop_before(Instant::now() + Duration::from_secs(1)), Ok(outcome));
  }

  #[test]
  fn late_adoption_is_not_confirmed() {
    let mut command = Command::new(find_python());
    command
      .args(["-c", "import time; time.sleep(30)"])
      .stdin(Stdio::piped())
      .stdout(Stdio::piped())
      .stderr(Stdio::piped());
    let (handoff_tx, handoff_rx) = sync_channel(1);
    let (_stop_tx, stop_rx) = sync_channel(1);
    let (complete_tx, complete_rx) = sync_channel(1);
    let deadline = Instant::now() + Duration::from_millis(300);
    thread::spawn(move || supervise_child(command, deadline, &handoff_tx, &stop_rx, &complete_tx));
    let handoff = handoff_rx
      .recv_timeout(Duration::from_secs(2))
      .expect("handoff")
      .expect("spawn");
    while Instant::now() <= deadline {
      thread::sleep(POLL_INTERVAL);
    }
    let _ = handoff.adopted.send(());
    assert!(handoff.confirmed.recv_timeout(Duration::from_secs(3)).is_err());
    assert_eq!(
      complete_rx
        .recv_timeout(Duration::from_secs(3))
        .expect("cleanup report")
        .reap_status,
      ReapStatus::Unconfirmed
    );
  }

  #[test]
  fn continuous_stderr_drain_returns_to_caller() {
    let mut child = Command::new(find_python())
      .args(["-c", "import os\nwhile True: os.write(2, b'x' * 4096)"])
      .stderr(Stdio::piped())
      .spawn()
      .expect("spawn continuous stderr fixture");
    let mut stderr = child.stderr.take().expect("fixture stderr");
    let flags = fcntl_getfl(&stderr).expect("read stderr flags");
    fcntl_setfl(&stderr, flags | OFlags::NONBLOCK).expect("set nonblocking stderr");
    thread::sleep(Duration::from_millis(50));
    let started = Instant::now();
    let mut diagnostics = Vec::new();
    drain_stderr(&mut stderr, &mut diagnostics);
    let elapsed = started.elapsed();
    child.kill().expect("kill fixture");
    let reap_deadline = Instant::now() + Duration::from_secs(2);
    while child.try_wait().expect("inspect fixture").is_none() {
      assert!(Instant::now() < reap_deadline, "fixture could not be reaped");
      thread::sleep(POLL_INTERVAL);
    }
    assert_ne!(diagnostics, [] as [u8; 0]);
    assert!(diagnostics.len() <= STDERR_LIMIT);
    assert!(elapsed < Duration::from_secs(1), "stderr drain took {elapsed:?}");
  }

  #[test]
  fn cleanup_closes_stderr_with_unknown_flags() {
    let mut child = Command::new(find_python())
      .args([
        "-c",
        "import os, signal, time\nsignal.signal(signal.SIGTERM, signal.SIG_IGN)\nos.write(1, b'R')\ntime.sleep(30)",
      ])
      .stdout(Stdio::piped())
      .stderr(Stdio::piped())
      .spawn()
      .expect("spawn cleanup fixture");
    let mut stdout = child.stdout.take().expect("fixture stdout");
    let flags = fcntl_getfl(&stdout).expect("inspect stdout");
    fcntl_setfl(&stdout, flags | OFlags::NONBLOCK).expect("set nonblocking stdout");
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut ready = [0; 1];
    loop {
      match stdout.read(&mut ready) {
        Ok(1) => break,
        Err(error) if error.kind() == ErrorKind::WouldBlock => {}
        result => panic!("unexpected readiness result: {result:?}"),
      }
      assert!(Instant::now() < deadline, "cleanup fixture did not become ready");
      thread::sleep(POLL_INTERVAL);
    }
    let stderr = child.stderr.take().expect("fixture stderr");
    let started = Instant::now();
    close_stderr_and_reap(&mut child, stderr).expect("cleanup without reading unknown stderr");
    assert!(started.elapsed() < Duration::from_secs(9), "cleanup exceeded its bound");
  }

  #[test]
  fn cancellation_stops_supervisor_flooding_stderr() {
    let base = temp_dir().join(format!(
      "sot-owner-flood-{}-{}",
      id(),
      SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock after epoch")
        .as_nanos()
    ));
    create_dir(&base).expect("exclusively create fixture directory");
    let script = base.join("supervisor.py");
    write(&script, "import os, signal, sys\nsignal.signal(signal.SIGTERM, signal.SIG_IGN)\nos.write(1, b'ready\\n')\nwhile True: os.write(2, b'x' * 4096)\n").expect("write flooding fixture");
    let start = SupervisorOwner::start(
      SupervisorInputs {
        supervisor: script,
        unshare: base.join("unshare"),
        runtime_python: find_python(),
        helper: base.join("helper"),
        config: base.join("config"),
      },
      Instant::now() + Duration::from_secs(5),
    );
    let mut owner = start.owner;
    let mut pipes = start.result.expect("start flooding fixture");
    let flags = fcntl_getfl(&pipes.stdout).expect("inspect stdout");
    fcntl_setfl(&pipes.stdout, flags | OFlags::NONBLOCK).expect("make stdout nonblocking");
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut ready = Vec::new();
    let mut buffer = [0; 32];
    while !ready.contains(&b'\n') {
      match pipes.stdout.read(&mut buffer) {
        Ok(0) => panic!("fixture closed before readiness"),
        Ok(count) => ready.extend_from_slice(&buffer[..count]),
        Err(error) if error.kind() == ErrorKind::WouldBlock => {}
        Err(error) => panic!("read fixture readiness: {error}"),
      }
      assert!(
        Instant::now() < deadline && ready.len() < 128,
        "fixture readiness timed out"
      );
      thread::sleep(POLL_INTERVAL);
    }
    assert_eq!(ready, b"ready\n");
    let cleanup = owner
      .stop_before(Instant::now() + Duration::from_secs(17))
      .expect("bounded cancellation and reap");
    assert_eq!(cleanup.reap_status, ReapStatus::Unconfirmed);
    let diagnostic = cleanup.diagnostics.expect("forced-kill diagnostic");
    assert!(diagnostic.contains("without workload cleanup attestation"));
    assert!(diagnostic.contains("SIGKILL"));
    remove_dir_all(&base).expect("remove fixture directory");
  }

  #[test]
  fn real_supervisor_relays_fixture_mcp_and_stops() {
    let base = temp_dir().join(format!(
      "sot-rust-owner-{}-{}",
      id(),
      SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock after epoch")
        .as_nanos()
    ));
    create_dir(&base).expect("exclusively create fixture directory");
    let python = find_python();
    let supervisor = Path::new(env!("CARGO_MANIFEST_DIR")).join("../build/public-session-supervisor.py");
    let helper = base.join("helper.py");
    let unshare = base.join("unshare.py");
    let config = base.join("config.json");
    write(
      &helper,
      "import json, os, sys, time\nfor line in sys.stdin:\n r=json.loads(line)\n if 'id' not in r: continue\n m=r.get('method')\n result={'protocolVersion':'2024-11-05','capabilities':{},'serverInfo':{'name':'fixture','version':'1'}} if m=='initialize' else {'tools':[{'name':'bm_search'},{'name':'bm_read'}]} if m=='tools/list' else {}\n print(json.dumps({'jsonrpc':'2.0','id':r['id'],'result':result}), flush=True)\ntime.sleep(3)\nos.write(2, b'teardown marker\\n')\n",
    )
    .expect("write MCP helper");
    set_permissions(&helper, Permissions::from_mode(0o700)).expect("make helper executable");
    write(
      &unshare,
      format!(
        "#!{}\nimport os, sys\nindex=sys.argv.index('--')\nos.execv(sys.argv[index+1], sys.argv[index+1:])\n",
        python.display()
      ),
    )
    .expect("write fake unshare");
    set_permissions(&unshare, Permissions::from_mode(0o700)).expect("make fake unshare executable");
    write(&config, "{}\n").expect("write config");

    let start = SupervisorOwner::start(
      SupervisorInputs {
        supervisor,
        unshare,
        runtime_python: python,
        helper,
        config,
      },
      Instant::now() + Duration::from_secs(10),
    );
    let mut owner = start.owner;
    let mut pipes = start.result.expect("spawn actual supervisor and adopt its pipes");
    pipes
      .stdin
      .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{}}\n")
      .expect("send MCP initialization");
    let mut stdout = pipes.stdout;
    let flags = fcntl_getfl(&stdout).expect("read stdout flags");
    fcntl_setfl(&stdout, flags | OFlags::NONBLOCK).expect("set nonblocking stdout");
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut response = Vec::new();
    let mut buffer = [0; 1024];
    loop {
      match stdout.read(&mut buffer) {
        Ok(0) => break,
        Ok(count) => {
          response.extend_from_slice(&buffer[..count]);
          if response.contains(&b'\n') {
            break;
          }
        }
        Err(error) if error.kind() == ErrorKind::WouldBlock => {}
        Err(error) => panic!("read MCP response: {error}"),
      }
      assert!(
        Instant::now() < deadline && response.len() < 8192,
        "MCP response timed out or exceeded limit"
      );
      thread::sleep(POLL_INTERVAL);
    }
    drop(stdout);
    drop(pipes.stdin);
    let stop = owner.stop_before(Instant::now() + Duration::from_secs(10));
    assert!(
      String::from_utf8_lossy(&response).contains("fixture"),
      "unexpected response: {response:?}; stop={stop:?}"
    );
    let stop = stop.expect("supervisor cleanup completion");
    assert_eq!(stop.reap_status, ReapStatus::Reaped);
    assert!(stop.diagnostics.expect("captured stderr").contains("teardown marker"));
    remove_dir_all(&base).expect("remove fixture directory");
  }

  #[test]
  fn a_reaped_supervisor_exit_zero_does_not_attest_cleanup() {
    let status = Command::new(find_python())
      .args(["-c", "raise SystemExit(0)"])
      .status()
      .expect("synthetic supervisor exit");
    let outcome = SupervisorCleanupOutcome::exited(status, None);
    assert_eq!(outcome.reap_status, ReapStatus::Unconfirmed);
    assert!(
      outcome
        .diagnostics
        .is_some_and(|diagnostic| diagnostic.contains("without workload cleanup attestation"))
    );
  }

  fn inputs(unshare: PathBuf) -> SupervisorInputs {
    SupervisorInputs {
      supervisor: PathBuf::from("/tmp/supervisor.py"),
      unshare,
      runtime_python: PathBuf::from("/usr/bin/python3"),
      helper: PathBuf::from("/tmp/helper.py"),
      config: PathBuf::from("/tmp/config.json"),
    }
  }

  fn find_python() -> PathBuf {
    split_paths(&env::var_os("PATH").expect("PATH is set"))
      .map(|directory| directory.join("python3"))
      .find_map(|path| path.canonicalize().ok().filter(|resolved| resolved.is_file()))
      .expect("find Python")
  }
}
