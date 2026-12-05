//! Owns an unrouted Linux public-session supervisor process.
//!
//! The caller supplies the executable paths. This module does not authenticate their provenance or establish
//! descendant containment. The worker attempts bounded direct-child teardown; a failed reap is reported. Persistent
//! wait errors prevent safe PID signaling and leave cleanup unguaranteed.

use crate::__internal::prelude::*;

const STDERR_LIMIT: usize = 64 * 1024;
const POLL_INTERVAL: Duration = Duration::from_millis(20);
// The supervisor needs its own TERM grace, group cleanup and diagnostic flush.
const TERM_GRACE: Duration = Duration::from_secs(6);
const KILL_POLL: Duration = Duration::from_secs(1);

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
  complete: Receiver<StdResult<String, String>>,
}

struct Handoff {
  pipes: SupervisorPipes,
  adopted: SyncSender<()>,
  confirmed: Receiver<()>,
}

impl SupervisorOwner {
  /// Spawns with a fixed argv and transfers the pipes only after the caller can adopt the process.
  pub(super) fn start(inputs: SupervisorInputs, deadline: Instant) -> StdResult<(Self, SupervisorPipes), String> {
    for (label, path) in [
      ("supervisor", &inputs.supervisor),
      ("unshare", &inputs.unshare),
      ("runtime Python", &inputs.runtime_python),
      ("helper", &inputs.helper),
      ("config", &inputs.config),
    ] {
      if !path.is_absolute() {
        return Err(format!("public session {label} path must be absolute"));
      }
    }
    if Instant::now() >= deadline {
      return Err("public supervisor start deadline elapsed".into());
    }

    let command = fixed_command(inputs);
    let (handoff_sender, handoff_receiver) = sync_channel(1);
    let (stop_sender, stop_receiver) = sync_channel(1);
    let (complete_sender, complete_receiver) = sync_channel(1);
    thread::spawn(move || {
      supervise_child(command, deadline, &handoff_sender, &stop_receiver, &complete_sender);
    });

    let remaining = deadline.saturating_duration_since(Instant::now());
    let handoff = handoff_receiver
      .recv_timeout(remaining)
      .map_err(|_| "public supervisor spawn or adoption timed out".to_owned())??;
    if Instant::now() >= deadline || handoff.adopted.send(()).is_err() {
      return Err("public supervisor could not be adopted before the deadline".into());
    }
    handoff
      .confirmed
      .recv_timeout(deadline.saturating_duration_since(Instant::now()))
      .map_err(|_| "public supervisor adoption was not confirmed before the deadline".to_owned())?;
    if Instant::now() >= deadline {
      return Err("public supervisor adoption confirmation arrived after the deadline".into());
    }
    Ok((
      Self {
        stop: stop_sender,
        complete: complete_receiver,
      },
      handoff.pipes,
    ))
  }

  /// Requests shutdown and waits only until the supplied deadline for the worker's reap signal.
  pub(super) fn stop_before(self, deadline: Instant) -> StdResult<String, String> {
    self.request_stop();
    self
      .complete
      .recv_timeout(deadline.saturating_duration_since(Instant::now()))
      .map_err(|_| "public supervisor did not finish before teardown deadline".to_owned())?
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
  complete: &SyncSender<StdResult<String, String>>,
) {
  if Instant::now() >= deadline {
    let _ = handoff.send(Err("supervisor spawn deadline elapsed".into()));
    return;
  }
  let mut child = match command.spawn() {
    Ok(child) => child,
    Err(error) => {
      let _ = handoff.send(Err(format!("supervisor spawn failed: {error}")));
      return;
    }
  };
  let Some(stderr) = child.stderr.take() else {
    let cleanup = terminate_and_reap(&mut child, None);
    let _ = handoff.send(Err(startup_error("supervisor stderr pipe unavailable", cleanup)));
    return;
  };
  let Ok(flags) = fcntl_getfl(&stderr) else {
    let cleanup = close_stderr_and_reap(&mut child, stderr);
    let _ = handoff.send(Err(startup_error("could not inspect supervisor stderr flags", cleanup)));
    return;
  };
  if fcntl_setfl(&stderr, flags | OFlags::NONBLOCK).is_err() {
    let cleanup = close_stderr_and_reap(&mut child, stderr);
    let _ = handoff.send(Err(startup_error(
      "could not enable bounded supervisor stderr drain",
      cleanup,
    )));
    return;
  }
  let Some(stdin) = child.stdin.take() else {
    let cleanup = terminate_and_reap(&mut child, Some(stderr));
    let _ = handoff.send(Err(startup_error("supervisor stdin pipe unavailable", cleanup)));
    return;
  };
  let Some(stdout) = child.stdout.take() else {
    let cleanup = terminate_and_reap(&mut child, Some(stderr));
    let _ = handoff.send(Err(startup_error("supervisor stdout pipe unavailable", cleanup)));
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
    let _ = terminate_and_reap(&mut child, Some(stderr));
    let _ = complete.send(Err("supervisor handoff receiver was dropped".into()));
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
  complete: &SyncSender<StdResult<String, String>>,
  deadline: Instant,
) {
  let mut diagnostics = Vec::new();
  let adopted = loop {
    drain_stderr(&mut stderr, &mut diagnostics);
    match child.try_wait() {
      Ok(Some(status)) => {
        drain_stderr(&mut stderr, &mut diagnostics);
        let _ = complete.send(Err(format!(
          "supervisor exited before adoption: {status}: {}",
          String::from_utf8_lossy(&diagnostics)
        )));
        return;
      }
      Err(error) => {
        let cleanup = terminate_and_reap(&mut child, Some(stderr));
        let _ = complete.send(Err(startup_error(&format!("supervisor wait failed: {error}"), cleanup)));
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
    let _ = complete.send(Err(startup_error(&message, cleanup)));
    return;
  }

  loop {
    drain_stderr(&mut stderr, &mut diagnostics);
    match child.try_wait() {
      Ok(Some(status)) => {
        drain_stderr(&mut stderr, &mut diagnostics);
        let _ = complete.send(Err(format!(
          "supervisor exited unexpectedly: {status}: {}",
          String::from_utf8_lossy(&diagnostics)
        )));
        return;
      }
      Err(error) => {
        let cleanup = terminate_and_reap(&mut child, Some(stderr));
        let _ = complete.send(Err(startup_error(&format!("supervisor wait failed: {error}"), cleanup)));
        return;
      }
      Ok(None) => {}
    }
    match stop.recv_timeout(POLL_INTERVAL) {
      Ok(()) | Err(RecvTimeoutError::Disconnected) => break,
      Err(RecvTimeoutError::Timeout) => {}
    }
  }
  let result = terminate_with_diagnostics(&mut child, Some(stderr), &mut diagnostics);
  let text = String::from_utf8_lossy(&diagnostics).into_owned();
  let result = match result {
    Ok(()) => Ok(text),
    Err(error) => Err(format!("{error}: {text}")),
  };
  let _ = complete.send(result);
}

fn startup_error(message: &str, cleanup: StdResult<(), String>) -> String {
  match cleanup {
    Ok(()) => message.to_owned(),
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

fn terminate_and_reap(child: &mut ProcessChild, mut stderr: Option<ProcessChildStderr>) -> StdResult<(), String> {
  terminate_with_diagnostics(child, stderr.take(), &mut Vec::new())
}

fn close_stderr_and_reap(child: &mut ProcessChild, stderr: ProcessChildStderr) -> StdResult<(), String> {
  // Its flags are unknown, so reading this pipe could block cleanup indefinitely.
  drop(stderr);
  terminate_and_reap(child, None)
}

fn terminate_with_diagnostics(
  child: &mut ProcessChild,
  mut stderr: Option<ProcessChildStderr>,
  diagnostics: &mut Vec<u8>,
) -> StdResult<(), String> {
  if retry_wait(child)?.is_none() {
    if let Some(pid) = Pid::from_raw(child.id().cast_signed()) {
      let _ = kill_process(pid, Signal::TERM);
    }
    let term_deadline = Instant::now() + TERM_GRACE;
    while Instant::now() < term_deadline {
      if retry_wait(child)?.is_some() {
        if let Some(stderr) = stderr.as_mut() {
          drain_stderr(stderr, diagnostics);
        }
        return Ok(());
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
        if retry_wait(child)?.is_some() {
          if let Some(stderr) = stderr.as_mut() {
            drain_stderr(stderr, diagnostics);
          }
          return Ok(());
        }
        thread::sleep(POLL_INTERVAL);
      }
    }
  }
  if retry_wait(child)?.is_some() {
    if let Some(stderr) = stderr.as_mut() {
      drain_stderr(stderr, diagnostics);
    }
    Ok(())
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
    let result = SupervisorOwner::start(inputs(PathBuf::from("/bin/true")), Instant::now());
    assert!(result.is_err());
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
    assert!(
      complete_rx
        .recv_timeout(Duration::from_secs(3))
        .expect("cleanup report")
        .is_err()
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
    let (owner, mut pipes) = SupervisorOwner::start(
      SupervisorInputs {
        supervisor: script,
        unshare: base.join("unshare"),
        runtime_python: find_python(),
        helper: base.join("helper"),
        config: base.join("config"),
      },
      Instant::now() + Duration::from_secs(5),
    )
    .expect("start flooding fixture");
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
    owner
      .stop_before(Instant::now() + Duration::from_secs(10))
      .expect("bounded cancellation and reap");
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
      "import json, os, signal, sys\ndef stop(*_):\n os.write(2, b'teardown marker\\n')\n sys.exit(0)\nsignal.signal(signal.SIGTERM, stop)\nfor line in sys.stdin:\n r=json.loads(line)\n if 'id' not in r: continue\n m=r.get('method')\n result={'protocolVersion':'2024-11-05','capabilities':{},'serverInfo':{'name':'fixture','version':'1'}} if m=='initialize' else {'tools':[{'name':'bm_search'},{'name':'bm_read'}]} if m=='tools/list' else {}\n print(json.dumps({'jsonrpc':'2.0','id':r['id'],'result':result}), flush=True)\n",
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

    let (owner, mut pipes) = SupervisorOwner::start(
      SupervisorInputs {
        supervisor,
        unshare,
        runtime_python: python,
        helper,
        config,
      },
      Instant::now() + Duration::from_secs(10),
    )
    .expect("spawn actual supervisor and adopt its pipes");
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
    let stop = owner.stop_before(Instant::now() + Duration::from_secs(10));
    drop(pipes.stdin);
    assert!(
      String::from_utf8_lossy(&response).contains("fixture"),
      "unexpected response: {response:?}; stop={stop:?}"
    );
    assert!(stop.expect("supervisor shut down cleanly").contains("teardown marker"));
    remove_dir_all(&base).expect("remove fixture directory");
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
