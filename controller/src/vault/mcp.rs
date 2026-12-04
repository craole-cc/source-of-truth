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

struct SessionIo {
  stdin: ProcessChildStdin,
  responses: std::sync::mpsc::Receiver<StdResult<String, String>>,
  next_id: u64,
}

impl McpSession {
  pub(super) fn connect(launcher: &Path) -> StdResult<Self, String> {
    Self::connect_with_environment(launcher, false)
  }

  pub(super) fn connect_isolated(launcher: &Path) -> StdResult<Self, String> {
    if !launcher.is_absolute() {
      return Err("skill broker launcher path must be absolute".into());
    }
    Self::connect_with_environment(launcher, true)
  }

  fn connect_with_environment(launcher: &Path, isolate_environment: bool) -> StdResult<Self, String> {
    let mut command = Command::new(launcher);
    if isolate_environment {
      command
        .env_clear()
        .env(
          "PATH",
          env::var_os("PATH").ok_or_else(|| "PATH is required to start the skill broker".to_owned())?,
        )
        .env("SOT_MCP_CONNECT_TIMEOUT", "5");
    }
    let child = command
      .stdin(Stdio::piped())
      .stdout(Stdio::piped())
      .stderr(Stdio::inherit())
      .spawn()
      .map_err(|error| format!("could not start isolated Basic Memory MCP server: {error}"))?;
    let child = ChildGuard::new(child);
    let stdin = child.take_stdin()?;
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
    let initialized = session.exchange(
      &json!({"jsonrpc":"2.0","method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"source-of-truth","version":"0.1.0"}}}),
      MCP_TIMEOUT,
    ).map_err(|error| format!("MCP initialize failed: {error}"))?;
    if initialized.get("error").is_some() {
      return Err("Basic Memory MCP initialization failed".into());
    }
    session
      .notify_initialized()
      .map_err(|error| format!("MCP initialized notification failed: {error}"))?;
    let tools = session
      .exchange(&json!({"jsonrpc":"2.0","method":"tools/list","params":{}}), MCP_TIMEOUT)
      .map_err(|error| format!("MCP tools/list failed: {error}"))?;
    let tool_list = tools
      .pointer("/result/tools")
      .and_then(Value::as_array)
      .ok_or_else(|| "Basic Memory MCP did not return its tool list".to_owned())?;
    for approved in ["bm_search", "bm_read"] {
      if !tool_list
        .iter()
        .any(|tool| tool.get("name").and_then(Value::as_str) == Some(approved))
      {
        return Err("Basic Memory MCP does not expose the approved read/search tools".into());
      }
    }
    Ok(session)
  }

  pub(super) fn request_method(&self, method: &str, params: &Value) -> StdResult<Value, String> {
    self
      .exchange(&json!({"jsonrpc":"2.0","method":method,"params":params}), MCP_TIMEOUT)
      .map_err(|error| format!("MCP {method} failed: {error}"))
  }

  pub(super) fn probe(&self) -> StdResult<(), String> {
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

  pub(super) fn call_tool(&self, tool_name: &str, arguments: &Value) -> StdResult<Value, String> {
    if !matches!(tool_name, "bm_search" | "bm_read") {
      return Err("Basic Memory tool is not allowlisted".into());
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
      Ok(_) => return Err("Basic Memory rejected the read/search request".into()),
      Err(error) => {
        self.child.kill();
        return Err(error);
      }
    };
    Ok(result.get("result").cloned().unwrap_or(result))
  }

  fn notify_initialized(&self) -> StdResult<(), String> {
    let mut io = self.io.lock().map_err(|_| "MCP session lock poisoned".to_owned())?;
    io.stdin
      .write_all(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n")
      .and_then(|()| io.stdin.flush())
      .map_err(|error| format!("could not initialize Basic Memory MCP session: {error}"))
  }

  fn exchange(&self, message: &Value, timeout: Duration) -> StdResult<Value, String> {
    let mut io = self.io.lock().map_err(|_| "MCP session lock poisoned".to_owned())?;
    let id = io.next_id;
    io.next_id += 1;
    let mut request = message.clone();
    if let Some(object) = request.as_object_mut() {
      object.insert("id".into(), Value::from(id));
    }
    let mut line = serde_json::to_vec(&request).map_err(|error| format!("could not encode MCP request: {error}"))?;
    line.push(b'\n');
    io.stdin
      .write_all(&line)
      .and_then(|()| io.stdin.flush())
      .map_err(|error| format!("could not write MCP request: {error}"))?;
    let mut total_bytes = 0usize;
    let deadline = std::time::Instant::now() + timeout;
    loop {
      let remaining = deadline.saturating_duration_since(std::time::Instant::now());
      let response_line = io.responses.recv_timeout(remaining).map_err(|error| match error {
        std::sync::mpsc::RecvTimeoutError::Timeout => "Basic Memory MCP response timed out".to_owned(),
        std::sync::mpsc::RecvTimeoutError::Disconnected => "Basic Memory MCP closed before replying".to_owned(),
      })??;
      total_bytes = total_bytes.saturating_add(response_line.len());
      if total_bytes > MAX_MCP_EXCHANGE_BYTES {
        return Err("Basic Memory MCP response exceeded the maximum size".into());
      }
      let Ok(response) = serde_json::from_str::<Value>(&response_line) else {
        continue;
      };
      if response.get("id").and_then(Value::as_u64) == Some(id) {
        drop(io);
        return Ok(response);
      }
    }
  }
}

fn read_responses(stdout: ProcessChildStdout, sender: &std::sync::mpsc::SyncSender<StdResult<String, String>>) {
  let mut stdout = BufReader::new(stdout);
  loop {
    let mut line = Vec::new();
    loop {
      let available = match stdout.fill_buf() {
        Ok([]) => return,
        Ok(available) => available,
        Err(error) => {
          let _ = sender.send(Err(format!("could not read MCP response: {error}")));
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
        let _ = sender.send(Err("Basic Memory MCP response exceeded the maximum line size".into()));
        return;
      }
      line.extend_from_slice(&available[..content_bytes]);
      stdout.consume(consumed);
      if has_newline {
        break;
      }
    }
    if sender
      .send(String::from_utf8(line).map_err(|error| format!("Basic Memory MCP returned invalid UTF-8: {error}")))
      .is_err()
    {
      return;
    }
  }
}

fn payload_text(response: &Value) -> StdResult<String, String> {
  if let Some(content) = response.pointer("/structuredContent") {
    return serde_json::to_string(content).map_err(|error| format!("could not encode MCP result: {error}"));
  }
  response
    .pointer("/content")
    .and_then(Value::as_array)
    .and_then(|content| content.iter().find_map(|item| item.get("text").and_then(Value::as_str)))
    .map(str::to_owned)
    .ok_or_else(|| "Basic Memory returned no readable result".into())
}

fn result_value(response: &Value) -> StdResult<Value, String> {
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

  fn take_stdin(&self) -> StdResult<ProcessChildStdin, String> {
    self
      .child
      .lock()
      .map_err(|_| "MCP child lock poisoned".to_owned())?
      .stdin
      .take()
      .ok_or_else(|| "MCP stdin unavailable".to_owned())
  }

  fn take_stdout(&self) -> StdResult<ProcessChildStdout, String> {
    self
      .child
      .lock()
      .map_err(|_| "MCP child lock poisoned".to_owned())?
      .stdout
      .take()
      .ok_or_else(|| "MCP stdout unavailable".to_owned())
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

pub(super) fn parse_search_results(response: &Value, limit: usize) -> StdResult<Vec<VaultSearchResult>, String> {
  let value = result_value(response)?;
  let payload = value.get("result").unwrap_or(&value);
  let results = payload
    .get("results")
    .and_then(Value::as_array)
    .ok_or_else(|| "Basic Memory search result has no results array".to_owned())?;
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
        Some(VaultSearchResult {
          title,
          path,
          snippet,
          score: item.get("score").and_then(Value::as_f64),
        })
      })
      .collect(),
  )
}
