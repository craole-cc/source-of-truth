//! Shared helpers for the Basic Memory prototype probes: the offline MCP
//! probe and the enumerated-closure probe. These replaced the former
//! Python probes (`tests/basic-memory-offline-mcp-probe.py` and
//! `tests/basic-memory-enumerated-closure-probe.py`); the subject under
//! test is still the pinned Basic Memory package — only the harness is
//! Rust now. Each probe binary includes this module via `#[path]`.
use {
  serde_json::{
    Value,
    json,
  },
  std::{
    env,
    fs,
    io::{
      self,
      BufRead,
      Read,
      Write,
    },
    os::unix::fs::MetadataExt,
    path::{
      Path,
      PathBuf,
    },
    process::{
      Child,
      ChildStdin,
      Command,
      Stdio,
    },
    sync::mpsc,
    thread,
    time::{
      Duration,
      Instant,
    },
  },
};

pub type Result<T> = std::result::Result<T, Box<dyn std::error::Error>>;

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(180);
const INDEX_TIMEOUT: Duration = Duration::from_secs(240);

pub fn default_timeout() -> Duration {
  DEFAULT_TIMEOUT
}

pub fn index_timeout() -> Duration {
  INDEX_TIMEOUT
}

fn hex(buffer: &[u8]) -> String {
  let mut out = String::with_capacity(buffer.len() * 2);
  for byte in buffer {
    out.push_str(&format!("{byte:02x}"));
  }
  out
}

/// Random marker with the same shape the Python probes used
/// (`<prefix>` + 24 hex characters from 12 random bytes).
pub fn random_marker(prefix: &str) -> Result<String> {
  let mut bytes = [0u8; 12];
  fs::File::open("/dev/urandom")?.read_exact(&mut bytes)?;
  Ok(format!("{prefix}{}", hex(&bytes)))
}

/// Create a fresh directory under the system temp dir and return its path.
/// Callers remove it (best effort) once the probe finishes.
pub fn temp_root(prefix: &str) -> Result<PathBuf> {
  let suffix = random_marker("")?;
  let path = env::temp_dir().join(format!("{prefix}{}-{}", std::process::id(), suffix));
  fs::create_dir(&path)?;
  Ok(path)
}

pub fn create_dir_all(path: &Path) -> Result<()> {
  fs::create_dir_all(path)?;
  Ok(())
}

pub fn write_text(path: &Path, text: &str) -> Result<()> {
  fs::write(path, text)?;
  Ok(())
}

pub struct Captured {
  pub status: i32,
  pub stdout: String,
  pub stderr: String,
}

impl Captured {
  pub fn combined(&self) -> String {
    format!("{}{}", self.stdout, self.stderr)
  }
  pub fn normalized(&self) -> String {
    self.combined().split_whitespace().collect::<Vec<_>>().join(" ")
  }
}

fn read_pipe<R: io::Read + Send + 'static>(mut pipe: R) -> mpsc::Receiver<Vec<u8>> {
  let (sender, receiver) = mpsc::channel();
  thread::spawn(move || {
    let mut buffer = Vec::new();
    let _ = pipe.read_to_end(&mut buffer);
    let _ = sender.send(buffer);
  });
  receiver
}

/// Run a command to completion with a deadline, capturing both streams.
/// On timeout the child is killed and an error is returned.
pub fn run_capture(command: &[String], timeout: Duration) -> Result<Captured> {
  let program = command.first().ok_or("empty command")?;
  let mut child = Command::new(program)
    .args(&command[1..])
    .stdin(Stdio::null())
    .stdout(Stdio::piped())
    .stderr(Stdio::piped())
    .spawn()?;
  let stdout_pipe = child.stdout.take().ok_or("child stdout missing")?;
  let stderr_pipe = child.stderr.take().ok_or("child stderr missing")?;
  let stdout_reader = read_pipe(stdout_pipe);
  let stderr_reader = read_pipe(stderr_pipe);
  let deadline = Instant::now() + timeout;
  let status = loop {
    match child.try_wait()? {
      Some(status) => break status,
      None => {
        if Instant::now() >= deadline {
          let _ = child.kill();
          let _ = child.wait();
          return Err(format!("command timed out after {}s: {command:?}", timeout.as_secs()).into());
        }
        thread::sleep(Duration::from_millis(25));
      }
    }
  };
  let stdout = stdout_reader.recv().unwrap_or_default();
  let stderr = stderr_reader.recv().unwrap_or_default();
  Ok(Captured {
    status: status.code().unwrap_or(-1),
    stdout: String::from_utf8_lossy(&stdout).into_owned(),
    stderr: String::from_utf8_lossy(&stderr).into_owned(),
  })
}

/// Run a command, requiring exit status 0; on failure the error carries
/// the command and both captured streams, matching the Python probes'
/// assertion formatting.
pub fn run_checked(command: &[String], label: &str, timeout: Duration) -> Result<Captured> {
  let captured = run_capture(command, timeout)?;
  if captured.status != 0 {
    return Err(
      format!(
        "{label} failed with status {}:\ncommand: {command:?}\nstdout:\n{}\nstderr:\n{}",
        captured.status, captured.stdout, captured.stderr
      )
      .into(),
    );
  }
  Ok(captured)
}

/// Inode numbers of the current process's network and PID namespaces.
pub fn namespace_inodes() -> Result<(u64, u64)> {
  let network = fs::metadata("/proc/self/ns/net")?.ino();
  let process = fs::metadata("/proc/self/ns/pid")?.ino();
  Ok((network, process))
}

/// Fail if any regular file under `state` contains the marker bytes.
pub fn assert_canary_absent(state: &Path, marker: &str) -> Result<()> {
  let canary = marker.as_bytes();
  let mut stack = vec![state.to_path_buf()];
  while let Some(dir) = stack.pop() {
    for entry in fs::read_dir(&dir)? {
      let entry = entry?;
      let path = entry.path();
      let metadata = match fs::metadata(&path) {
        Ok(metadata) => metadata,
        Err(_) => continue,
      };
      if metadata.is_dir() {
        stack.push(path);
      } else if metadata.is_file() {
        let contents = fs::read(&path)?;
        if contents.windows(canary.len()).any(|w| w == canary) {
          return Err(
            format!(
              "private body canary was persisted in Basic Memory state: {}",
              path.display()
            )
            .into(),
          );
        }
      }
    }
  }
  Ok(())
}

pub fn result_json(result: &Value) -> String {
  serde_json::to_string(result).unwrap_or_default()
}

pub fn is_error(result: &Value) -> bool {
  result.get("isError").and_then(Value::as_bool).unwrap_or(false)
}

pub fn text_content(result: &Value) -> String {
  result
    .get("content")
    .and_then(Value::as_array)
    .map(|blocks| {
      blocks
        .iter()
        .filter(|block| block.get("type").and_then(Value::as_str) == Some("text"))
        .filter_map(|block| block.get("text").and_then(Value::as_str))
        .collect::<Vec<_>>()
        .join("\n")
    })
    .unwrap_or_default()
}

fn results_array(candidate: &Value) -> Option<Vec<Value>> {
  let entries = candidate.get("results")?.as_array()?;
  if entries.iter().all(Value::is_object) {
    Some(entries.clone())
  } else {
    None
  }
}

/// Extract structured `results` entries from a `bm_search` result: either
/// `structuredContent.results` or a JSON text block carrying `results`.
/// (Only the enumerated-closure probe consumes this.)
#[allow(dead_code)]
pub fn search_entries(result: &Value) -> Result<Vec<Value>> {
  if let Some(structured) = result.get("structuredContent") {
    if let Some(entries) = results_array(structured) {
      return Ok(entries);
    }
  }
  if let Some(blocks) = result.get("content").and_then(Value::as_array) {
    for block in blocks {
      if block.get("type").and_then(Value::as_str) != Some("text") {
        continue;
      }
      let Some(text) = block.get("text").and_then(Value::as_str) else {
        continue;
      };
      let Ok(parsed) = serde_json::from_str::<Value>(text) else {
        continue;
      };
      if let Some(entries) = results_array(&parsed) {
        return Ok(entries);
      }
    }
  }
  Err(
    format!(
      "JSON bm_search returned neither structured results nor a JSON result payload: {}",
      result_json(result)
    )
    .into(),
  )
}

/// Minimal newline-delimited JSON-RPC MCP client over a child's stdio,
/// mirroring the engine's session handshake (protocol 2024-11-05).
pub struct McpClient {
  child: Child,
  stdin: Option<ChildStdin>,
  lines: mpsc::Receiver<String>,
  next_id: u64,
}

impl McpClient {
  pub fn spawn(command: &[String]) -> Result<Self> {
    let program = command.first().ok_or("empty command")?;
    let mut child = Command::new(program)
      .args(&command[1..])
      .stdin(Stdio::piped())
      .stdout(Stdio::piped())
      .stderr(Stdio::inherit())
      .spawn()?;
    let stdin = child.stdin.take().ok_or("child stdin missing")?;
    let stdout = child.stdout.take().ok_or("child stdout missing")?;
    let (sender, receiver) = mpsc::channel::<String>();
    thread::spawn(move || {
      let reader = io::BufReader::new(stdout);
      for line in reader.lines() {
        match line {
          Ok(line) => {
            if sender.send(line).is_err() {
              break;
            }
          }
          Err(_) => break,
        }
      }
    });
    Ok(Self {
      child,
      stdin: Some(stdin),
      lines: receiver,
      next_id: 1,
    })
  }

  fn send(&mut self, payload: &Value) -> Result<()> {
    let stdin = self.stdin.as_mut().ok_or("MCP stdin closed")?;
    let mut line = serde_json::to_string(payload)?;
    line.push('\n');
    stdin.write_all(line.as_bytes())?;
    stdin.flush()?;
    Ok(())
  }

  fn request(&mut self, method: &str, params: Value) -> Result<Value> {
    let id = self.next_id;
    self.next_id += 1;
    self.send(&json!({"jsonrpc": "2.0", "id": id, "method": method, "params": params}))?;
    let deadline = Instant::now() + DEFAULT_TIMEOUT;
    loop {
      let remaining = deadline.saturating_duration_since(Instant::now());
      if remaining.is_zero() {
        return Err(format!("MCP {method} timed out").into());
      }
      let line = match self.lines.recv_timeout(remaining) {
        Ok(line) => line,
        Err(mpsc::RecvTimeoutError::Timeout) => {
          return Err(format!("MCP {method} timed out").into());
        }
        Err(mpsc::RecvTimeoutError::Disconnected) => {
          return Err(format!("MCP server closed stdout during {method}").into());
        }
      };
      let Ok(value) = serde_json::from_str::<Value>(&line) else {
        continue;
      };
      if value.get("id").and_then(Value::as_u64) != Some(id) {
        continue;
      }
      if let Some(error) = value.get("error") {
        return Err(format!("MCP {method} returned an error: {error}").into());
      }
      return Ok(value.get("result").cloned().unwrap_or(Value::Null));
    }
  }

  pub fn initialize(&mut self) -> Result<Value> {
    let result = self.request(
      "initialize",
      json!({
        "protocolVersion": "2024-11-05",
        "capabilities": {},
        "clientInfo": {"name": "source-of-truth-basic-memory-probe", "version": "0.1.0"}
      }),
    )?;
    self.send(&json!({"jsonrpc": "2.0", "method": "notifications/initialized"}))?;
    Ok(result)
  }

  pub fn list_tools(&mut self) -> Result<Vec<String>> {
    let result = self.request("tools/list", json!({}))?;
    let names = result
      .get("tools")
      .and_then(Value::as_array)
      .map(|tools| {
        tools
          .iter()
          .filter_map(|tool| tool.get("name").and_then(Value::as_str).map(ToOwned::to_owned))
          .collect::<Vec<_>>()
      })
      .unwrap_or_default();
    Ok(names)
  }

  pub fn call_tool(&mut self, name: &str, arguments: Value) -> Result<Value> {
    self.request("tools/call", json!({"name": name, "arguments": arguments}))
  }

  pub fn close(&mut self) {
    self.stdin.take();
    let deadline = Instant::now() + Duration::from_secs(10);
    loop {
      match self.child.try_wait() {
        Ok(Some(_)) => break,
        Ok(None) => {
          if Instant::now() >= deadline {
            let _ = self.child.kill();
            let _ = self.child.wait();
            break;
          }
          thread::sleep(Duration::from_millis(25));
        }
        Err(_) => break,
      }
    }
  }
}

impl Drop for McpClient {
  fn drop(&mut self) {
    self.stdin.take();
    let _ = self.child.kill();
    let _ = self.child.wait();
  }
}

#[cfg(test)]
mod tests {
  use {
    super::*,
    std::os::unix::fs::PermissionsExt,
  };

  fn write_stub(dir: &Path) -> Result<PathBuf> {
    let script = dir.join("mcp-stub.sh");
    // Stub MCP server: newline JSON-RPC, canned responses per method.
    let body = r#"#!/bin/sh
while IFS= read -r line; do
  id=$(printf '%s' "$line" | grep -m 1 -o '"id":[0-9]*' | cut -d: -f2)
  case "$line" in
    *'"method":"initialize"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"protocolVersion":"2024-11-05","capabilities":{},"serverInfo":{"name":"stub","version":"1"}}}\n' "$id" ;;
    *'"method":"notifications/initialized"'*) ;;
    *'"method":"tools/list"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"tools":[{"name":"bm_search"},{"name":"bm_read"}]}}\n' "$id" ;;
    *'"name":"bm_read"'*'private-canary'*|*'private-canary'*'"name":"bm_read"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"isError":true,"content":[{"type":"text","text":"NOT_FOUND: private-canary.md"}]}}\n' "$id" ;;
    *'"name":"bm_search"'*)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"structuredContent":{"results":[{"path":"synthetic-public-note.md"}]},"content":[{"type":"text","text":"1 result"}]}}\n' "$id" ;;
    *)
      printf '{"jsonrpc":"2.0","id":%s,"result":{"content":[{"type":"text","text":"ok"}]}}\n' "$id" ;;
  esac
done
"#;
    fs::write(&script, body)?;
    let mut perms = fs::metadata(&script)?.permissions();
    perms.set_mode(0o755);
    fs::set_permissions(&script, perms)?;
    Ok(script)
  }

  #[test]
  fn mcp_client_round_trip() -> Result<()> {
    let root = temp_root("basic-memory-probe-common-test-")?;
    let outcome = run_stub_round_trip(&root);
    let _ = fs::remove_dir_all(&root);
    outcome
  }

  fn run_stub_round_trip(root: &Path) -> Result<()> {
    let stub = write_stub(root)?;
    let mut client = McpClient::spawn(&[stub.to_string_lossy().into_owned()])?;
    let initialized = client.initialize()?;
    assert_eq!(
      initialized.get("protocolVersion").and_then(Value::as_str),
      Some("2024-11-05")
    );
    let tools = client.list_tools()?;
    assert!(tools.iter().any(|name| name == "bm_search"));
    assert!(tools.iter().any(|name| name == "bm_read"));
    let search = client.call_tool(
      "bm_search",
      json!({"query": "marker", "mode": "semantic", "project": "p", "page_size": 10}),
    )?;
    assert!(!is_error(&search));
    let entries = search_entries(&search)?;
    assert_eq!(entries.len(), 1);
    assert_eq!(
      entries[0].get("path").and_then(Value::as_str),
      Some("synthetic-public-note.md")
    );
    let read = client.call_tool("bm_read", json!({"identifier": "private-canary.md", "project": "p"}))?;
    assert!(is_error(&read));
    assert!(text_content(&read).contains("NOT_FOUND"));
    client.close();
    Ok(())
  }

  #[test]
  fn search_entries_falls_back_to_text_payload() {
    let result = json!({
      "content": [{"type": "text", "text": "{\"results\": [{\"path\": \"a.md\"}]}"}]
    });
    let entries = search_entries(&result).expect("entries from text payload");
    assert_eq!(entries.len(), 1);
  }

  #[test]
  fn random_marker_shape() -> Result<()> {
    let marker = random_marker("public-offline-canary-")?;
    assert!(marker.starts_with("public-offline-canary-"));
    let suffix = &marker["public-offline-canary-".len()..];
    assert_eq!(suffix.len(), 24);
    assert!(suffix.bytes().all(|b| b.is_ascii_hexdigit()));
    Ok(())
  }
}
