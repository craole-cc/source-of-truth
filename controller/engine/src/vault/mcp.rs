use {
  super::snapshot::validate_vault_path,
  crate::__internal::prelude::*,
};

const MCP_TIMEOUT: Duration = Duration::from_secs(15);
const MAX_MCP_LINE_BYTES: usize = 24 * 1024 * 1024 + 256 * 1024;
const MAX_MCP_EXCHANGE_BYTES: usize = MAX_MCP_LINE_BYTES * 2;

pub(super) struct McpSession {
  child: ChildGuard,
  io: Mutex<SessionIo>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SessionIdentity {
  pub(super) launcher: PathBuf,
  pub(super) commit: String,
}

pub(super) struct SessionSlot {
  pub(super) identity: Option<SessionIdentity>,
  pub(super) session: Option<McpSession>,
}

impl SessionIdentity {
  pub(super) fn new(launcher: &Path, commit: &str) -> Self {
    Self {
      launcher: launcher.to_path_buf(),
      commit: commit.to_owned(),
    }
  }

  pub(super) fn matches(&self, launcher: &Path, commit: &str) -> bool {
    self.launcher == launcher && self.commit == commit
  }
}

impl SessionSlot {
  pub(super) const fn empty() -> Self {
    Self {
      identity: None,
      session: None,
    }
  }

  #[cfg(test)]
  pub(super) fn bound(launcher: &Path, commit: &str, session: Option<McpSession>) -> Self {
    Self {
      identity: Some(SessionIdentity::new(launcher, commit)),
      session,
    }
  }
}

struct SessionIo {
  stdin: ProcessChildStdin,
  responses: std::sync::mpsc::Receiver<Result<String>>,
  next_id: u64,
}

impl McpSession {
  pub(super) fn connect(launcher: &Path) -> Result<Self> {
    Self::connect_with_environment(launcher, false, None)
  }

  #[cfg(test)]
  pub(super) fn connect_test_command(command: Command) -> Result<Self> {
    Self::connect_command(command, None)
  }

  pub(super) fn connect_isolated(launcher: &Path, deadline: Instant) -> Result<Self> {
    if !launcher.is_absolute() {
      return Err(Error::RuleSelectionInvalid {
        message: "skill broker launcher path must be absolute".into(),
      });
    }
    Self::connect_with_environment(launcher, true, Some(deadline))
  }

  fn connect_with_environment(launcher: &Path, isolate_environment: bool, deadline: Option<Instant>) -> Result<Self> {
    let mut command = Command::new(launcher);
    if isolate_environment {
      command.env_clear().env(
        "PATH",
        configuration::external_os("PATH").ok_or_else(|| Error::RuleSelectionInvalid {
          message: "PATH is required to start the skill broker".into(),
        })?,
      );
      command.env(configuration::env_key("MCP_CONNECT_TIMEOUT"), "5");
    }
    Self::connect_command(command, deadline)
  }

  fn connect_command(mut command: Command, deadline: Option<Instant>) -> Result<Self> {
    let child = command
      .stdin(Stdio::piped())
      .stdout(Stdio::piped())
      .stderr(Stdio::inherit())
      .spawn()
      .map_err(|source| Error::McpServerSpawnIsolated { source })?;
    let child = ChildGuard::new(child);
    let stdin = child.take_stdin()?;
    let flags = fcntl_getfl(&stdin).map_err(|source| Error::McpStdinInspect { source })?;
    fcntl_setfl(&stdin, flags | OFlags::NONBLOCK).map_err(|source| Error::McpStdinNonblocking { source })?;
    let stdout = child.take_stdout()?;
    let (sender, responses) = std::sync::mpsc::sync_channel(1);
    thread::spawn(move || read_responses(stdout, &sender));
    let session = Self {
      child,
      io: Mutex::new(SessionIo {
        stdin,
        responses,
        next_id: 1,
      }),
    };
    let initialized = session.exchange_with_deadline(
      &json!({"jsonrpc":"2.0","method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":configuration::APP_SLUG,"version":"0.1.0"}}}),
      MCP_TIMEOUT,
      deadline,
    )?;
    if initialized.get("error").is_some() {
      return Err(Error::RuleSelectionInvalid {
        message: "Basic Memory MCP initialization failed".into(),
      });
    }
    session.notify_initialized(deadline)?;
    let tools = session.exchange_with_deadline(
      &json!({"jsonrpc":"2.0","method":"tools/list","params":{}}),
      MCP_TIMEOUT,
      deadline,
    )?;
    let tool_list = tools
      .pointer("/result/tools")
      .and_then(Value::as_array)
      .ok_or_else(|| Error::RuleSelectionInvalid {
        message: "Basic Memory MCP did not return its tool list".into(),
      })?;
    for approved in ["bm_search", "bm_read"] {
      if !tool_list
        .iter()
        .any(|tool| tool.get("name").and_then(Value::as_str) == Some(approved))
      {
        return Err(Error::RuleSelectionInvalid {
          message: "Basic Memory MCP does not expose the approved read/search tools".into(),
        });
      }
    }
    Ok(session)
  }

  pub(super) fn request_method_before(&self, method: &str, params: &Value, deadline: Instant) -> Result<Value> {
    self.exchange_with_deadline(
      &json!({"jsonrpc":"2.0","method":method,"params":params}),
      MCP_TIMEOUT,
      Some(deadline),
    )
  }

  pub(super) fn probe(&self) -> Result<()> {
    let arguments = json!({
      "query": "source of truth",
      "page": 1,
      "page_size": 1,
      "mode": "text",
      "output_format": "json",
      "project": "sot-fixtures"
    });
    let _ = self.call_tool("bm_search", &arguments)?;
    Ok(())
  }

  pub(super) fn call_tool(&self, tool_name: &str, arguments: &Value) -> Result<Value> {
    if !matches!(tool_name, "bm_search" | "bm_read") {
      return Err(Error::RuleSelectionInvalid {
        message: "Basic Memory tool is not allowlisted".into(),
      });
    }
    let result = self.exchange(
      &json!({"jsonrpc":"2.0","method":"tools/call","params":{"name":tool_name,"arguments":arguments}}),
      MCP_TIMEOUT,
    );
    let result = match result {
      Ok(result)
        if result.get("error").is_none()
          && result.pointer("/result/isError").and_then(Value::as_bool) != Some(true) =>
      {
        result
      }
      Ok(_) => {
        return Err(Error::RuleSelectionInvalid {
          message: "Basic Memory rejected the read/search request".into(),
        });
      }
      Err(error) => {
        self.child.kill();
        return Err(error);
      }
    };
    Ok(result.get("result").cloned().unwrap_or(result))
  }

  fn notify_initialized(&self, overall_deadline: Option<Instant>) -> Result<()> {
    let request_deadline = Instant::now() + MCP_TIMEOUT;
    let deadline = overall_deadline.map_or(request_deadline, |overall| overall.min(request_deadline));
    let io = self.io.lock().map_err(|poisoned| {
      drop(poisoned);
      Error::LockPoisoned {
        resource: "MCP session",
      }
    })?;
    self.write_line(
      &io,
      b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n",
      deadline,
      request_deadline,
      overall_deadline,
    )
  }

  fn exchange(&self, message: &Value, timeout: Duration) -> Result<Value> {
    self.exchange_with_deadline(message, timeout, None)
  }

  fn exchange_with_deadline(
    &self,
    message: &Value,
    timeout: Duration,
    overall_deadline: Option<Instant>,
  ) -> Result<Value> {
    let request_deadline = Instant::now() + timeout;
    let deadline = overall_deadline.map_or(request_deadline, |overall| overall.min(request_deadline));
    if Instant::now() >= deadline {
      return Err(timeout_error(overall_deadline, request_deadline));
    }
    let mut io = self.io.lock().map_err(|poisoned| {
      drop(poisoned);
      Error::LockPoisoned {
        resource: "MCP session",
      }
    })?;
    let id = io.next_id;
    io.next_id += 1;
    let mut request = message.clone();
    if let Some(object) = request.as_object_mut() {
      object.insert("id".into(), Value::from(id));
    }
    let mut line = serde_json::to_vec(&request).map_err(|source| Error::McpEncodeRequest { source })?;
    line.push(b'\n');
    self.write_line(&io, &line, deadline, request_deadline, overall_deadline)?;
    let mut total_bytes = 0usize;
    loop {
      let remaining = deadline.saturating_duration_since(Instant::now());
      let response_line = io.responses.recv_timeout(remaining).map_err(|error| match error {
        std::sync::mpsc::RecvTimeoutError::Timeout => timeout_error(overall_deadline, request_deadline),
        std::sync::mpsc::RecvTimeoutError::Disconnected => Error::RuleSelectionInvalid {
          message: "Basic Memory MCP closed before replying".into(),
        },
      })??;
      total_bytes = total_bytes.saturating_add(response_line.len());
      if total_bytes > MAX_MCP_EXCHANGE_BYTES {
        return Err(Error::RuleSelectionInvalid {
          message: "Basic Memory MCP response exceeded the maximum size".into(),
        });
      }
      let Ok(response) = serde_json::from_str::<Value>(&response_line) else {
        continue;
      };
      if response.get("id").and_then(Value::as_u64) == Some(id) {
        if overall_deadline.is_some_and(|overall| Instant::now() >= overall) {
          return Err(Error::RuleSelectionInvalid {
            message: "public skill materialization exceeded its overall deadline".into(),
          });
        }
        drop(io);
        return Ok(response);
      }
    }
  }

  fn write_line(
    &self,
    io: &SessionIo,
    line: &[u8],
    deadline: Instant,
    request_deadline: Instant,
    overall_deadline: Option<Instant>,
  ) -> Result<()> {
    let mut offset = 0;
    while offset < line.len() {
      if Instant::now() >= deadline {
        self.child.kill();
        return Err(Error::RuleSelectionInvalid {
          message: format!(
            "MCP request write timed out: {}",
            write_timeout_error(overall_deadline, request_deadline)
          ),
        });
      }
      match write_fd(&io.stdin, &line[offset..]) {
        Ok(0) => {
          return Err(Error::RuleSelectionInvalid {
            message: "MCP request stdin accepted a zero-byte write".into(),
          });
        }
        Ok(written) => offset += written,
        Err(Errno::AGAIN) => {
          let remaining = deadline.saturating_duration_since(Instant::now());
          let timeout = Timespec::try_from(remaining).map_err(|source| Error::McpWriteTimeoutInvalid {
            source: Box::new(source),
          })?;
          let mut descriptors = [PollFd::new(&io.stdin, PollFlags::OUT)];
          match poll(&mut descriptors, Some(&timeout)) {
            Ok(0) => {
              self.child.kill();
              return Err(Error::RuleSelectionInvalid {
                message: format!(
                  "MCP request write timed out: {}",
                  write_timeout_error(overall_deadline, request_deadline)
                ),
              });
            }
            Ok(_) | Err(Errno::INTR) => {}
            Err(source) => return Err(Error::McpStdinWait { source }),
          }
        }
        Err(Errno::INTR) => {}
        Err(error) => {
          return Err(Error::McpWriteRequest {
            source: IOError::from_raw_os_error(error.raw_os_error()),
          });
        }
      }
    }
    Ok(())
  }
}

fn timeout_error(overall_deadline: Option<Instant>, request_deadline: Instant) -> Error {
  if overall_deadline.is_some_and(|overall| overall <= request_deadline) {
    Error::RuleSelectionInvalid {
      message: "public skill materialization exceeded its overall deadline".into(),
    }
  } else {
    Error::RuleSelectionInvalid {
      message: "Basic Memory MCP response timed out".into(),
    }
  }
}

fn write_timeout_error(overall_deadline: Option<Instant>, request_deadline: Instant) -> String {
  if overall_deadline.is_some_and(|overall| overall <= request_deadline) {
    "public skill materialization exceeded its overall deadline".into()
  } else {
    "Basic Memory MCP request write timed out".into()
  }
}

fn read_responses(stdout: ProcessChildStdout, sender: &std::sync::mpsc::SyncSender<Result<String>>) {
  let mut stdout = BufReader::new(stdout);
  loop {
    let mut line = Vec::new();
    loop {
      let available = match stdout.fill_buf() {
        Ok([]) => return,
        Ok(available) => available,
        Err(source) => {
          let _ = sender.send(Err(Error::McpReadResponse { source }));
          return;
        }
      };
      let consumed = available
        .iter()
        .position(|byte| *byte == b'\n')
        .map_or(available.len(), |index| index + 1);
      let has_newline = available.get(consumed.saturating_sub(1)) == Some(&b'\n');
      let content_bytes = if has_newline { consumed - 1 } else { consumed };
      if line.len().saturating_add(content_bytes) > MAX_MCP_LINE_BYTES {
        let _ = sender.send(Err(Error::RuleSelectionInvalid {
          message: "Basic Memory MCP response exceeded the maximum line size".into(),
        }));
        return;
      }
      line.extend_from_slice(&available[..content_bytes]);
      stdout.consume(consumed);
      if has_newline {
        break;
      }
    }
    if sender
      .send(String::from_utf8(line).map_err(|source| Error::McpInvalidUtf8 {
        source: source.utf8_error(),
      }))
      .is_err()
    {
      return;
    }
  }
}

fn payload_text(response: &Value) -> Result<String> {
  if let Some(content) = response.pointer("/structuredContent") {
    return serde_json::to_string(content).map_err(|source| Error::McpEncodeResult { source });
  }
  response
    .pointer("/content")
    .and_then(Value::as_array)
    .and_then(|content| content.iter().find_map(|item| item.get("text").and_then(Value::as_str)))
    .map(str::to_owned)
    .ok_or_else(|| Error::RuleSelectionInvalid {
      message: "Basic Memory returned no readable result".into(),
    })
}

fn result_value(response: &Value) -> Result<Value> {
  if let Some(value) = response.get("structuredContent") {
    return Ok(value.clone());
  }
  let text = payload_text(response)?;
  Ok(serde_json::from_str(&text).unwrap_or(Value::String(text)))
}

struct ChildGuard {
  child: Arc<Mutex<ProcessChild>>,
}

impl ChildGuard {
  fn new(child: ProcessChild) -> Self {
    Self {
      child: Arc::new(Mutex::new(child)),
    }
  }

  fn take_stdin(&self) -> Result<ProcessChildStdin> {
    self
      .child
      .lock()
      .map_err(|poisoned| {
        drop(poisoned);
        Error::LockPoisoned { resource: "MCP child" }
      })?
      .stdin
      .take()
      .ok_or(Error::VaultMcpStdinUnavailable)
  }

  fn take_stdout(&self) -> Result<ProcessChildStdout> {
    self
      .child
      .lock()
      .map_err(|poisoned| {
        drop(poisoned);
        Error::LockPoisoned { resource: "MCP child" }
      })?
      .stdout
      .take()
      .ok_or(Error::VaultMcpStdoutUnavailable)
  }

  fn kill(&self) {
    if let Ok(mut child) = self.child.lock() {
      let _ = child.kill();
    }
  }
}

impl Drop for ChildGuard {
  fn drop(&mut self) {
    if let Ok(mut child) = self.child.lock()
      && child.try_wait().ok().flatten().is_none()
    {
      let _ = child.kill();
      let _ = child.wait();
    }
  }
}

pub(super) fn parse_search_results(response: &Value, limit: usize) -> Result<Vec<Hit>> {
  let value = result_value(response)?;
  let payload = value.get("result").unwrap_or(&value);
  let results = payload
    .get("results")
    .and_then(Value::as_array)
    .ok_or_else(|| Error::RuleSelectionInvalid {
      message: "Basic Memory search result has no results array".into(),
    })?;
  Ok(
    results
      .iter()
      .take(limit)
      .filter_map(|item| {
        let path = item.get("file_path").or_else(|| item.get("path"))?.as_str()?.to_owned();
        if validate_vault_path(&path).is_err() {
          return None;
        }
        let title = item.get("title").and_then(Value::as_str).unwrap_or(&path).to_owned();
        let snippet = item
          .get("snippet")
          .or_else(|| item.get("content"))
          .and_then(Value::as_str)
          .unwrap_or_default()
          .chars()
          .take(512)
          .collect();
        Some(Hit {
          title,
          id: EntryId::new(path),
          snippet,
          score: item.get("score").and_then(Value::as_f64),
          // The basic-memory project mirrors the public projection.
          visibility: Visibility::Public,
          source: Some("index".into()),
        })
      })
      .collect(),
  )
}

#[cfg(test)]
mod tests {
  use super::*;

  #[cfg(target_os = "linux")]
  fn supervisor_readiness(child: &mut ProcessChild) -> StdResult<Vec<u8>, String> {
    let stdout = child.stdout.as_mut().ok_or("supervisor stdout unavailable")?;
    let flags = fcntl_getfl(&*stdout).map_err(|error| error.to_string())?;
    fcntl_setfl(&*stdout, flags | OFlags::NONBLOCK).map_err(|error| error.to_string())?;
    let deadline = Instant::now() + Duration::from_secs(5);
    let mut response = Vec::new();
    let mut buffer = [0; 256];
    loop {
      match stdout.read(&mut buffer) {
        Ok(0) => return Err("supervisor closed before readiness".into()),
        Ok(count) => {
          response.extend_from_slice(&buffer[..count]);
          if response.contains(&b'\n') {
            return Ok(response);
          }
          if response.len() >= buffer.len() {
            return Err("supervisor readiness exceeded bound".into());
          }
        }
        Err(error) if error.kind() == ErrorKind::WouldBlock => {}
        Err(error) => return Err(error.to_string()),
      }
      if Instant::now() >= deadline {
        return Err("supervisor readiness timed out".into());
      }
      thread::sleep(Duration::from_millis(20));
    }
  }

  #[cfg(target_os = "linux")]
  fn supervisor_diagnostics(child: &mut ProcessChild) -> StdResult<Vec<u8>, String> {
    let stderr = child.stderr.as_mut().ok_or("supervisor stderr unavailable")?;
    let flags = fcntl_getfl(&*stderr).map_err(|error| error.to_string())?;
    fcntl_setfl(&*stderr, flags | OFlags::NONBLOCK).map_err(|error| error.to_string())?;
    let mut output = Vec::new();
    let mut buffer = [0; 1024];
    loop {
      match stderr.read(&mut buffer) {
        Ok(0) => return Ok(output),
        Ok(count) => {
          output.extend_from_slice(&buffer[..count]);
          if output.len() > 8192 {
            return Err("supervisor diagnostics exceeded bound".into());
          }
        }
        Err(error) if error.kind() == ErrorKind::WouldBlock => return Ok(output),
        Err(error) => return Err(error.to_string()),
      }
    }
  }

  #[cfg(target_os = "linux")]
  #[test]
  fn public_supervisor_stops_when_its_rust_spawning_thread_exits() {
    let base = temp_dir().join(format!(
      "supervisor-thread-{}-{}",
      id(),
      SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock is after UNIX epoch")
        .as_nanos()
    ));
    create_dir(&base).expect("exclusively create supervisor fixture");
    let python = split_paths(&configuration::external_os("PATH").expect("PATH is set"))
      .map(|directory| directory.join("python3"))
      .find_map(|path| path.canonicalize().ok().filter(|resolved| resolved.is_file()))
      .expect("find Python in the declared environment");
    let unshare = base.join("unshare.py");
    let helper = base.join("helper.py");
    let config = base.join("config.json");
    write(
      &unshare,
      format!(
        "#!{}\nimport os, sys\nindex = sys.argv.index('--')\nos.execv(sys.argv[index + 1], sys.argv[index + 1:])\n",
        python.display()
      ),
    )
    .expect("write fake unshare");
    write(
      &helper,
      "import sys, time\nprint('{\"ready\":true}', flush=True)\ntime.sleep(60)\n",
    )
    .expect("write synthetic helper");
    write(&config, "{}\n").expect("write synthetic config");
    for executable in [&unshare, &helper] {
      set_permissions(executable, Permissions::from_mode(0o700)).expect("make fixture executable");
    }
    let supervisor = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../build/public-session-supervisor.py");
    let (child_sender, child_receiver) = sync_channel(1);
    let (release_sender, release_receiver) = sync_channel::<()>(1);
    let spawning_thread = thread::spawn(move || {
      let child = Command::new(&python)
        .arg(supervisor)
        .args(["--broker-pid", &id().to_string(), "--unshare"])
        .arg(unshare)
        .arg("--runtime-python")
        .arg(python)
        .arg("--helper")
        .arg(helper)
        .arg("--config")
        .arg(config)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn();
      if child_sender.send(child).is_ok() {
        let _ = release_receiver.recv_timeout(Duration::from_secs(10));
      }
    });
    let mut child = child_receiver
      .recv_timeout(Duration::from_secs(5))
      .expect("spawning thread returns a child")
      .expect("spawn supervisor");
    let ready = supervisor_readiness(&mut child);
    let alive_before_release = child.try_wait().map(|status| status.is_none());
    let _ = release_sender.send(());
    spawning_thread.join().expect("join spawning thread");
    let deadline = Instant::now() + Duration::from_secs(5);
    let status = loop {
      match child.try_wait() {
        Ok(Some(status)) => break Some(status),
        Ok(None) => {}
        Err(_) => break None,
      }
      if Instant::now() >= deadline {
        break None;
      }
      thread::sleep(Duration::from_millis(20));
    };
    if status.is_none() {
      let _ = child.kill();
      let reap_deadline = Instant::now() + Duration::from_secs(2);
      while Instant::now() < reap_deadline {
        if !matches!(child.try_wait(), Ok(None)) {
          break;
        }
        thread::sleep(Duration::from_millis(20));
      }
    }
    let diagnostics = supervisor_diagnostics(&mut child);
    remove_dir_all(&base).expect("remove supervisor fixture");
    assert_eq!(ready.expect("read readiness"), b"{\"ready\":true}\n");
    assert!(
      alive_before_release.expect("inspect supervisor"),
      "supervisor exited before its spawning thread"
    );
    assert_eq!(
      status.and_then(|status| status.code()),
      Some(241),
      "unexpected supervisor status"
    );
    assert_eq!(diagnostics.expect("read bounded diagnostics"), b"");
  }

  #[test]
  fn mcp_request_write_deadline_handles_a_stalled_stdin_reader() {
    let base = temp_dir().join(format!(
      "mcp-stalled-reader-{}-{}",
      id(),
      SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock is after UNIX epoch")
        .as_nanos()
    ));
    create_dir_all(&base).expect("create stalled reader fixture");
    let launcher = base.join("stalled-reader.py");
    let pid_path = base.join("launcher.pid");
    let script = r#"#!/usr/bin/env python3
import json, os, sys, time
pid_path = __PID_PATH__
with open(pid_path, "w", encoding="utf-8") as output:
    output.write(str(os.getpid()))
for line in sys.stdin:
    try:
        request = json.loads(line)
    except Exception:
        continue
    if "id" not in request:
        continue
    if request.get("method") == "initialize":
        result = {"protocolVersion":"2024-11-05","capabilities":{},"serverInfo":{"name":"stalled-fixture","version":"1"}}
    elif request.get("method") == "tools/list":
        result = {"tools":[{"name":"bm_search"},{"name":"bm_read"}]}
        print(json.dumps({"jsonrpc":"2.0","id":request["id"],"result":result}), flush=True)
        break
    else:
        result = {}
    print(json.dumps({"jsonrpc":"2.0","id":request["id"],"result":result}), flush=True)
time.sleep(30)
"#
    .replace(
      "__PID_PATH__",
      &serde_json::to_string(pid_path.to_str().expect("fixture path is UTF-8")).expect("encode pid path"),
    );
    write(&launcher, script).expect("write stalled reader launcher");
    set_permissions(&launcher, Permissions::from_mode(0o700)).expect("make launcher executable");

    let session = McpSession::connect_isolated(&launcher, Instant::now() + Duration::from_secs(5))
      .expect("connect stalled reader fixture");
    let pid = read_to_string(&pid_path).expect("launcher wrote its process ID");
    let started = Instant::now();
    let result = session.exchange(
      &json!({"jsonrpc":"2.0","method":"probe","params":{"padding":"x".repeat(8 * 1024 * 1024)}}),
      Duration::from_millis(250),
    );
    let elapsed = started.elapsed();
    let error = result.unwrap_err();
    let message = error.web_message();
    assert!(
      message.contains("MCP request write timed out"),
      "unexpected error: {error}"
    );
    assert!(
      !message.contains("response timed out"),
      "write timeout was misreported: {error}"
    );
    assert!(elapsed < Duration::from_secs(2), "write took {elapsed:?}");
    drop(session);
    assert!(
      !Path::new(&format!("/proc/{pid}")).exists(),
      "launcher still exists after cleanup"
    );
    remove_dir_all(&base).expect("remove stalled reader fixture");
  }
}
