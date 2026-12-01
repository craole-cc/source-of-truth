//! Keeps external stdio clients attached to the active read-only vault session.

use {
  super::mcp::McpSession,
  crate::__internal::prelude::*,
};

const MAX_REQUEST_BYTES: usize = 3 * 1024 * 1024;

pub(super) struct Broker {
  task: tokio::task::JoinHandle<()>,
  socket: PathBuf,
}

impl Broker {
  pub(super) fn start(state_dir: &Path, session: Arc<Mutex<Option<McpSession>>>) -> StdResult<(Self, PathBuf), String> {
    let socket = socket_path(state_dir)?;
    let client = state_dir.join("mcp-client");
    remove_stale_socket(&socket)?;
    let listener =
      UnixListener::bind(&socket).map_err(|error| format!("could not create MCP broker socket: {error}"))?;
    set_permissions(&socket, Permissions::from_mode(0o600))
      .map_err(|error| format!("could not secure MCP broker socket: {error}"))?;
    write_client(&client, &socket)?;
    let launcher_pointer = state_dir.join("current-launcher");
    let task = tokio::spawn(run(listener, session, launcher_pointer));
    Ok((Self { task, socket }, client))
  }
}

fn socket_path(state_dir: &Path) -> StdResult<PathBuf, String> {
  let digest = Sha256::digest(state_dir.as_os_str().as_encoded_bytes());
  let mut identity = String::with_capacity(24);
  for byte in &digest[..12] {
    write!(&mut identity, "{byte:02x}").expect("writing to a string cannot fail");
  }
  // Keep this outside the app's per-process runtime directory. Existing stdio
  // clients retain this path after the app exits and use it to find the next
  // broker instance on restart.
  let directory = Path::new("/tmp").join(format!("sot-mcp-{}-{identity}", geteuid().as_raw()));
  match fs::symlink_metadata(&directory) {
    Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() && metadata.uid() == geteuid().as_raw() => {
      set_permissions(&directory, Permissions::from_mode(0o700))
        .map_err(|error| format!("could not secure MCP broker directory: {error}"))?;
    }
    Ok(_) => return Err("MCP broker directory must be an owner-controlled directory".into()),
    Err(error) if error.kind() == ErrorKind::NotFound => {
      fs::create_dir(&directory).map_err(|error| format!("could not create MCP broker directory: {error}"))?;
      set_permissions(&directory, Permissions::from_mode(0o700))
        .map_err(|error| format!("could not secure MCP broker directory: {error}"))?;
    }
    Err(error) => return Err(format!("could not inspect MCP broker directory: {error}")),
  }
  Ok(directory.join("broker.sock"))
}

impl Drop for Broker {
  fn drop(&mut self) {
    self.task.abort();
    if fs::symlink_metadata(&self.socket).is_ok_and(|metadata| metadata.file_type().is_socket()) {
      let _ = fs::remove_file(&self.socket);
    }
    if let Some(directory) = self.socket.parent()
      && fs::symlink_metadata(directory).is_ok_and(|metadata| {
        metadata.is_dir() && !metadata.file_type().is_symlink() && metadata.uid() == geteuid().as_raw()
      })
    {
      let _ = fs::remove_dir(directory);
    }
  }
}

fn remove_stale_socket(socket: &Path) -> StdResult<(), String> {
  let Ok(metadata) = fs::symlink_metadata(socket) else {
    return Ok(());
  };
  if metadata.file_type().is_symlink() || !metadata.file_type().is_socket() {
    return Err("refusing to replace a non-socket MCP broker path".into());
  }
  fs::remove_file(socket).map_err(|error| format!("could not remove stale MCP broker socket: {error}"))
}

fn write_client(client: &Path, socket: &Path) -> StdResult<(), String> {
  let temporary = client.with_extension("tmp");
  if let Ok(metadata) = fs::symlink_metadata(&temporary) {
    if metadata.file_type().is_symlink() || !metadata.file_type().is_file() {
      return Err("refusing to replace an unsafe temporary MCP client launcher".into());
    }
    fs::remove_file(&temporary).map_err(|error| format!("could not remove stale MCP client launcher: {error}"))?;
  }
  let mut file = OpenOptions::new()
    .write(true)
    .create_new(true)
    .mode(0o700)
    .open(&temporary)
    .map_err(|error| format!("could not create MCP client launcher: {error}"))?;
  let socket = serde_json::to_string(socket.as_os_str().as_encoded_bytes())
    .map_err(|error| format!("could not encode MCP broker path: {error}"))?;
  // JSON encodes the path as bytes; decode it in Python so unusual path characters remain safe.
  let source = format!(
    "#!/usr/bin/env python3\nimport json, os, socket, sys, time\npath = bytes({socket}).decode()\nfor line in sys.stdin.buffer:\n    try:\n        request = json.loads(line)\n    except Exception:\n        continue\n    if not isinstance(request, dict) or 'id' not in request:\n        continue\n    deadline = time.monotonic() + float(os.environ.get(\"SOT_MCP_CONNECT_TIMEOUT\", \"600\"))\n    while True:\n        try:\n            with socket.socket(socket.AF_UNIX, socket.SOCK_STREAM) as channel:\n                channel.connect(path)\n                channel.sendall(line)\n                channel.shutdown(socket.SHUT_WR)\n                response = bytearray()\n                while not response.endswith(b'\\n'):\n                    part = channel.recv(65536)\n                    if not part:\n                        break\n                    response.extend(part)\n                if not response:\n                    raise ConnectionError(\"MCP broker closed before replying\")\n                sys.stdout.buffer.write(response)\n                sys.stdout.buffer.flush()\n                break\n        except OSError as error:\n            if time.monotonic() >= deadline:\n                sys.stderr.write(f'MCP broker unavailable: {{error}}\\n')\n                sys.exit(1)\n            time.sleep(0.2)\n"
  );
  file
    .write_all(source.as_bytes())
    .map_err(|error| format!("could not write MCP client launcher: {error}"))?;
  drop(file);
  fs::rename(&temporary, client).map_err(|error| format!("could not activate MCP client launcher: {error}"))
}

async fn run(listener: UnixListener, session: Arc<Mutex<Option<McpSession>>>, launcher: PathBuf) {
  loop {
    match listener.accept().await {
      Ok((stream, _)) => {
        let session = Arc::clone(&session);
        let launcher = launcher.clone();
        tokio::spawn(async move {
          let _ = handle(stream, session, launcher).await;
        });
      }
      Err(error) => eprintln!("MCP broker accept failed: {error}"),
    }
  }
}

async fn handle(
  mut stream: UnixStream,
  session: Arc<Mutex<Option<McpSession>>>,
  launcher: PathBuf,
) -> StdResult<(), String> {
  let mut request = Vec::new();
  let read = TokioBufReader::new((&mut stream).take((MAX_REQUEST_BYTES + 1) as u64))
    .read_until(b'\n', &mut request)
    .await
    .map_err(|error| format!("could not read MCP broker request: {error}"))?;
  if read == 0 || request.len() > MAX_REQUEST_BYTES {
    return Err("MCP broker request exceeded the maximum size".into());
  }
  let response = match serde_json::from_slice::<Value>(&request) {
    Ok(request) => dispatch(request, session, launcher).await,
    Err(_) => Some(json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Invalid JSON"}})),
  };
  if let Some(response) = response {
    let mut line = serde_json::to_vec(&response).map_err(|error| format!("could not encode MCP response: {error}"))?;
    line.push(b'\n');
    stream
      .write_all(&line)
      .await
      .map_err(|error| format!("could not write MCP broker response: {error}"))?;
  }
  Ok(())
}

async fn dispatch(request: Value, session: Arc<Mutex<Option<McpSession>>>, launcher: PathBuf) -> Option<Value> {
  let id = request.get("id")?.clone();
  let method = request.get("method").and_then(Value::as_str).unwrap_or_default();
  let result = match method {
    "initialize" => Ok(json!({
      "protocolVersion":"2024-11-05",
      "capabilities":{"tools":{"listChanged":false}},
      "serverInfo":{"name":"source-of-truth-vault","version":"0.1.0"}
    })),
    "tools/list" => Ok(json!({"tools": [
      {"name":"bm_search","description":"Search the read-only Source of Truth vault.","inputSchema":{"type":"object","properties":{"query":{"type":"string"}},"required":["query"]},"annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true}},
      {"name":"bm_read","description":"Read an entry from the read-only Source of Truth vault.","inputSchema":{"type":"object","properties":{"identifier":{"type":"string"}},"required":["identifier"]},"annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true}}
    ]})),
    "tools/call" => {
      let params = request.get("params").cloned().unwrap_or_default();
      let name = params
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
      let arguments = fixed_project_arguments(&name, params.get("arguments").cloned().unwrap_or_default());
      if matches!(name.as_str(), "bm_search" | "bm_read") {
        tokio::task::spawn_blocking(move || {
          let session = session
            .lock()
            .map_err(|_| "Vault MCP session lock poisoned".to_owned())?;
          call_active_tool(session, &launcher, &name, &arguments)
        })
        .await
        .unwrap_or_else(|error| Err(format!("MCP tool request failed: {error}")))
      } else {
        Err("Only bm_search and bm_read are exposed by the read-only vault connection.".to_owned())
      }
    }
    "ping" => Ok(json!({})),
    _ => Err(format!("Unsupported MCP method: {method}")),
  };
  Some(match result {
    Ok(result) => json!({"jsonrpc":"2.0","id":id,"result":result}),
    Err(message) => json!({"jsonrpc":"2.0","id":id,"error":{"code":-32000,"message":message}}),
  })
}

fn call_active_tool(
  mut active: std::sync::MutexGuard<'_, Option<McpSession>>,
  launcher_pointer: &Path,
  name: &str,
  arguments: &Value,
) -> StdResult<Value, String> {
  if active.is_none() {
    *active = Some(connect_current(launcher_pointer)?);
  }
  let result = active
    .as_ref()
    .expect("active MCP session was just created")
    .call_tool(name, arguments);
  if let Err(error) = &result
    && transport_error(error)
  {
    *active = None;
    *active = Some(connect_current(launcher_pointer)?);
    return active
      .as_ref()
      .expect("active MCP session was just reconnected")
      .call_tool(name, arguments);
  }
  result
}

fn connect_current(launcher_pointer: &Path) -> StdResult<McpSession, String> {
  let launcher =
    read_to_string(launcher_pointer).map_err(|_| "Vault Search is still preparing its read-only index.".to_owned())?;
  let launcher = PathBuf::from(launcher);
  if !launcher.is_absolute() {
    return Err("The active read-only vault launcher path is invalid.".into());
  }
  McpSession::connect(&launcher)
}

fn transport_error(error: &str) -> bool {
  [
    "could not write MCP request",
    "closed before replying",
    "response timed out",
  ]
  .iter()
  .any(|pattern| error.contains(pattern))
}

fn fixed_project_arguments(name: &str, mut arguments: Value) -> Value {
  if !arguments.is_object() {
    arguments = json!({});
  }
  if matches!(name, "bm_search" | "bm_read")
    && let Some(arguments) = arguments.as_object_mut()
  {
    arguments.insert("project".into(), Value::from("sot-fixtures"));
  }
  arguments
}

#[cfg(test)]
mod tests {
  use {
    super::*,
    tokio::io::{
      AsyncBufReadExt,
      AsyncWriteExt,
    },
  };

  #[test]
  fn read_tools_are_pinned_to_the_prepared_project() {
    for name in ["bm_search", "bm_read"] {
      let arguments = fixed_project_arguments(name, json!({"project":"other-project","query":"hello"}));
      assert_eq!(arguments.get("project").and_then(Value::as_str), Some("sot-fixtures"));
    }
  }

  #[tokio::test]
  async fn existing_stdio_client_reconnects_after_broker_restart() {
    let state_dir = temp_state_dir();
    let session = Arc::new(Mutex::new(None));
    let (broker, client) = Broker::start(&state_dir, Arc::clone(&session)).expect("initial broker starts");
    assert!(broker.socket.to_string_lossy().starts_with("/tmp/sot-mcp-"));
    assert_eq!(
      fs::metadata(&broker.socket)
        .expect("broker socket exists")
        .permissions()
        .mode()
        & 0o777,
      0o600
    );
    assert_eq!(
      fs::metadata(broker.socket.parent().expect("broker socket directory"))
        .expect("broker socket directory exists")
        .permissions()
        .mode()
        & 0o777,
      0o700
    );
    assert_eq!(
      fs::metadata(&client)
        .expect("stable client launcher exists")
        .permissions()
        .mode()
        & 0o777,
      0o700
    );
    let mut process = TokioCommand::new(&client)
      .stdin(Stdio::piped())
      .stdout(Stdio::piped())
      .stderr(Stdio::null())
      .spawn()
      .expect("generated stdio launcher starts");
    let mut input = process.stdin.take().expect("launcher stdin is piped");
    let mut output = TokioBufReader::new(process.stdout.take().expect("launcher stdout is piped"));
    input
      .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{}}\n")
      .await
      .expect("write initialize request");
    let mut line = String::new();
    output.read_line(&mut line).await.expect("read initialize response");
    let response: Value = serde_json::from_str(&line).expect("initialize response is JSON");
    assert_eq!(
      response.pointer("/result/serverInfo/name").and_then(Value::as_str),
      Some("source-of-truth-vault")
    );

    drop(broker);
    tokio::task::yield_now().await;
    let (restarted, restarted_client) =
      Broker::start(&state_dir, session).expect("broker restarts in same state directory");
    assert_eq!(
      client, restarted_client,
      "client launcher path stays stable across app restarts"
    );
    input
      .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\",\"params\":{}}\n")
      .await
      .expect("write tools/list request");
    line.clear();
    output.read_line(&mut line).await.expect("read tools/list response");
    let response: Value = serde_json::from_str(&line).expect("tools/list response is JSON");
    let names: Vec<&str> = response
      .pointer("/result/tools")
      .and_then(Value::as_array)
      .expect("broker returns tool list")
      .iter()
      .filter_map(|tool| tool.get("name").and_then(Value::as_str))
      .collect();
    assert_eq!(names, ["bm_search", "bm_read"]);
    input
      .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":3,\"method\":\"tools/call\",\"params\":{\"name\":\"bm_write\",\"arguments\":{}}}\n")
      .await
      .expect("write denied tool request");
    line.clear();
    output.read_line(&mut line).await.expect("read denied tool response");
    let response: Value = serde_json::from_str(&line).expect("denied tool response is JSON");
    assert!(
      response
        .pointer("/error/message")
        .and_then(Value::as_str)
        .is_some_and(|message| message.contains("Only bm_search and bm_read"))
    );

    drop(input);
    let _ = process.kill().await;
    let _ = process.wait().await;
    drop(restarted);
    let _ = fs::remove_dir_all(state_dir);
  }

  fn temp_state_dir() -> PathBuf {
    let path = temp_dir().join(format!("sot broker test {}", id()));
    fs::create_dir(&path).expect("create isolated test state");
    set_permissions(&path, Permissions::from_mode(0o700)).expect("secure isolated test state");
    path
  }
}
