//! Keeps external stdio clients attached to the active read-only vault session.

use {
  super::{
    mcp::McpSession,
    rules::select_summaries,
  },
  crate::__internal::prelude::*,
};

const MAX_REQUEST_BYTES: usize = 3 * 1024 * 1024;
const MAX_RULE_SELECTION_RESULT_BYTES: usize = 8_192;

pub(super) struct Broker {
  task: tokio::task::JoinHandle<()>,
  socket: PathBuf,
}

impl Broker {
  pub(super) fn start(
    state_dir: &Path,
    root: &Path,
    session: Arc<Mutex<Option<McpSession>>>,
  ) -> StdResult<(Self, PathBuf), String> {
    let root = root
      .canonicalize()
      .map_err(|error| format!("could not resolve selector resource root: {error}"))?;
    let selector = trusted_resource(&root, "build/select-rules.py");
    let project_map = trusted_resource(&root, "build/rule-projects.json");
    let socket = socket_path(state_dir)?;
    let client = state_dir.join("mcp-client");
    remove_stale_socket(&socket)?;
    let listener =
      UnixListener::bind(&socket).map_err(|error| format!("could not create MCP broker socket: {error}"))?;
    set_permissions(&socket, Permissions::from_mode(0o600))
      .map_err(|error| format!("could not secure MCP broker socket: {error}"))?;
    write_client(&client, &socket)?;
    let launcher_pointer = state_dir.join("current-launcher");
    let task = tokio::spawn(run(listener, session, launcher_pointer, selector, project_map));
    Ok((Self { task, socket }, client))
  }
}

fn trusted_resource(root: &Path, relative: &str) -> Option<PathBuf> {
  let path = root.join(relative);
  let metadata = fs::symlink_metadata(&path).ok()?;
  if metadata.file_type().is_symlink() || !metadata.is_file() {
    return None;
  }
  let canonical = path.canonicalize().ok()?;
  if !canonical.starts_with(root) {
    return None;
  }
  Some(canonical)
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

async fn run(
  listener: UnixListener,
  session: Arc<Mutex<Option<McpSession>>>,
  launcher: PathBuf,
  selector: Option<PathBuf>,
  project_map: Option<PathBuf>,
) {
  loop {
    match listener.accept().await {
      Ok((stream, _)) => {
        let session = Arc::clone(&session);
        let launcher = launcher.clone();
        let selector = selector.clone();
        let project_map = project_map.clone();
        tokio::spawn(async move {
          let _ = handle(stream, session, launcher, selector, project_map).await;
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
  selector: Option<PathBuf>,
  project_map: Option<PathBuf>,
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
    Ok(request) => dispatch(request, session, launcher, selector, project_map).await,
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

async fn dispatch(
  request: Value,
  session: Arc<Mutex<Option<McpSession>>>,
  launcher: PathBuf,
  selector: Option<PathBuf>,
  project_map: Option<PathBuf>,
) -> Option<Value> {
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
      {"name":"bm_read","description":"Read an entry from the read-only Source of Truth vault. Set exact_source=true to return the original Markdown bytes from the active archive snapshot, with its commit and SHA-256.","inputSchema":{"type":"object","properties":{"identifier":{"type":"string"},"exact_source":{"type":"boolean","description":"Return exact UTF-8 source from the active archived vault snapshot, with version metadata."},"expected_snapshot_commit":{"type":"string","description":"Reject the read if the active archived snapshot differs from the commit returned by sot_rules_select."}},"required":["identifier"]},"annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true}},
      {"name":"sot_rules_select","description":"Select scoped rule summaries from the active read-only vault snapshot. Full rule text is read separately with bm_read exact_source=true and expected_snapshot_commit.","inputSchema":{"type":"object","properties":{"project":{"type":"string","description":"Explicit stable project slug from trusted task/workspace context; never inferred from paths."},"language":{"type":"string"},"path":{"type":"string","description":"Project-relative POSIX source path."},"task":{"type":"string"}},"required":["project"]},"annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true}}
    ]})),
    "tools/call" => {
      let params = request.get("params").cloned().unwrap_or_default();
      let name = params
        .get("name")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
      let exact_source =
        name == "bm_read" && params.pointer("/arguments/exact_source").and_then(Value::as_bool) == Some(true);
      let expected_snapshot = name == "bm_read" && params.pointer("/arguments/expected_snapshot_commit").is_some();
      let arguments = fixed_project_arguments(&name, params.get("arguments").cloned().unwrap_or_default());
      if name == "sot_rules_select" {
        tokio::task::spawn_blocking(move || {
          call_rules_select(
            &session,
            &launcher,
            selector.as_deref(),
            project_map.as_deref(),
            &arguments,
          )
        })
        .await
        .unwrap_or_else(|_| Err("Rule selection did not complete.".to_owned()))
      } else if name == "bm_read" && expected_snapshot && !exact_source {
        Err("expected_snapshot_commit requires exact_source: true".to_owned())
      } else if matches!(name.as_str(), "bm_search" | "bm_read") {
        tokio::task::spawn_blocking(move || {
          if exact_source {
            return call_exact_source(&session, &launcher, &arguments);
          }
          let session = session
            .lock()
            .map_err(|_| "Vault MCP session lock poisoned".to_owned())?;
          let mut arguments = arguments;
          if name == "bm_read"
            && let Some(arguments) = arguments.as_object_mut()
          {
            arguments.remove("exact_source");
            arguments.remove("expected_snapshot_commit");
          }
          call_active_tool(session, &launcher, &name, &arguments)
        })
        .await
        .unwrap_or_else(|error| Err(format!("MCP tool request failed: {error}")))
      } else {
        Err("Only bm_search, bm_read, and sot_rules_select are exposed by the read-only vault connection.".to_owned())
      }
    }
    "ping" => Ok(json!({})),
    _ => Err(format!("Unsupported MCP method: {method}")),
  };
  Some(match result {
    Ok(result)
      if method == "tools/call"
        && request.pointer("/params/name").and_then(Value::as_str) == Some("sot_rules_select") =>
    {
      bounded_rule_selection_response(&id, &result)
    }
    Ok(result) => json!({"jsonrpc":"2.0","id":id,"result":result}),
    Err(message) => json!({"jsonrpc":"2.0","id":id,"error":{"code":-32000,"message":message}}),
  })
}

fn bounded_rule_selection_response(id: &Value, result: &Value) -> Value {
  let serialized_size = serde_json::to_vec(result).map_or(usize::MAX, |serialized| serialized.len());
  if serialized_size <= MAX_RULE_SELECTION_RESULT_BYTES {
    return json!({"jsonrpc":"2.0","id":id,"result":result});
  }

  json!({
    "jsonrpc":"2.0",
    "id":id,
    "error":{
      "code":-32000,
      "message":"Rule selection result exceeds the 8192-byte limit; no matching rules were omitted. Narrow the language, path, or task scope only if that still selects every rule needed for the work; otherwise the current result cannot be delivered within this limit."
    }
  })
}

fn call_exact_source(
  session: &Mutex<Option<McpSession>>,
  launcher_pointer: &Path,
  arguments: &Value,
) -> StdResult<Value, String> {
  // Refresh retires old generations only after replacing the session under
  // this same lock, so an in-flight exact read can finish from its generation.
  let _active = session
    .lock()
    .map_err(|_| "Vault MCP session lock poisoned".to_owned())?;
  let pointer_metadata = fs::symlink_metadata(launcher_pointer)
    .map_err(|_| "Vault Search is still preparing its read-only index.".to_owned())?;
  if pointer_metadata.file_type().is_symlink() || !pointer_metadata.is_file() {
    return Err("The active read-only vault pointer is invalid.".into());
  }
  let launcher =
    read_to_string(launcher_pointer).map_err(|_| "Vault Search is still preparing its read-only index.".to_owned())?;
  let launcher = PathBuf::from(launcher);
  let state_dir = launcher_pointer
    .parent()
    .ok_or_else(|| "The active read-only vault state path is invalid.".to_owned())?;
  read_exact_source(state_dir, &launcher, arguments)
}

fn read_exact_source(state_dir: &Path, launcher: &Path, arguments: &Value) -> StdResult<Value, String> {
  let identifier = arguments
    .get("identifier")
    .and_then(Value::as_str)
    .ok_or_else(|| "exact_source requires an entry path from bm_search".to_owned())?;
  super::snapshot::validate_vault_path(identifier)?;
  if !is_rule_path(identifier) {
    return Err("exact_source is limited to Markdown entries under a visibility-level rules directory.".into());
  }
  let commit = super::snapshot::snapshot_commit(state_dir, launcher)
    .ok_or_else(|| "The active read-only vault snapshot is invalid.".to_owned())?;
  if let Some(expected) = arguments.get("expected_snapshot_commit") {
    let expected = expected
      .as_str()
      .ok_or_else(|| "expected_snapshot_commit must be a snapshot commit string".to_owned())?;
    if expected != commit {
      return Err("The active snapshot changed after rule selection; select rules again.".into());
    }
  }
  let generation = launcher
    .parent()
    .ok_or_else(|| "The active read-only vault snapshot path is invalid.".to_owned())?;
  let source_root = generation.join("source/library");
  let source_path = source_root.join(identifier);
  for base in [&generation.join("source"), &source_root] {
    let metadata = fs::symlink_metadata(base)
      .map_err(|_| "The requested path is not present in the active archived vault.".to_owned())?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
      return Err("The archived vault path contains a symlink or a non-directory component.".into());
    }
  }
  let mut component_path = source_root.clone();
  let mut components = Path::new(identifier).components().peekable();
  while let Some(component) = components.next() {
    component_path.push(component.as_os_str());
    let metadata = fs::symlink_metadata(&component_path)
      .map_err(|_| "The requested path is not present in the active archived vault.".to_owned())?;
    let is_last = components.peek().is_none();
    if metadata.file_type().is_symlink() || (is_last && !metadata.is_file()) || (!is_last && !metadata.is_dir()) {
      return Err("The requested archived entry path contains a symlink or a non-regular component.".into());
    }
    if is_last && metadata.len() > super::MAX_ENTRY_BYTES as u64 {
      return Err("The requested archived entry exceeds the size limit.".into());
    }
  }
  let root = source_root
    .canonicalize()
    .map_err(|error| format!("could not resolve archived vault root: {error}"))?;
  let metadata = fs::symlink_metadata(&source_path)
    .map_err(|_| "The requested path is not present in the active archived vault.".to_owned())?;
  if !metadata.is_file() || metadata.len() > super::MAX_ENTRY_BYTES as u64 {
    return Err("The requested archived entry is not a regular Markdown file within the size limit.".into());
  }
  let canonical = source_path
    .canonicalize()
    .map_err(|error| format!("could not resolve archived entry path: {error}"))?;
  if !canonical.starts_with(&root) {
    return Err("The requested path escapes the active archived vault.".into());
  }
  let bytes = fs::read(&canonical).map_err(|error| format!("could not read archived entry: {error}"))?;
  if bytes.len() > super::MAX_ENTRY_BYTES {
    return Err("The requested archived entry exceeds the size limit.".into());
  }
  let source = String::from_utf8(bytes.clone())
    .map_err(|_| "The requested archived entry is not valid UTF-8 Markdown.".to_owned())?;
  let digest = Sha256::digest(&bytes);
  let mut sha256 = String::with_capacity(64);
  for byte in digest {
    write!(&mut sha256, "{byte:02x}").expect("writing to a string cannot fail");
  }
  Ok(json!({
    "content": [{"type":"text","text":source}],
    "structuredContent": {"source_sha256":sha256,"snapshot_commit":commit}
  }))
}

fn call_rules_select(
  session: &Mutex<Option<McpSession>>,
  launcher_pointer: &Path,
  selector: Option<&Path>,
  project_map: Option<&Path>,
  arguments: &Value,
) -> StdResult<Value, String> {
  let _active = session
    .lock()
    .map_err(|_| "Vault MCP session lock poisoned".to_owned())?;
  let pointer_metadata = fs::symlink_metadata(launcher_pointer)
    .map_err(|_| "Vault Search is still preparing its read-only index.".to_owned())?;
  if pointer_metadata.file_type().is_symlink() || !pointer_metadata.is_file() {
    return Err("The active read-only vault pointer is invalid.".into());
  }
  let launcher = PathBuf::from(
    read_to_string(launcher_pointer).map_err(|_| "Vault Search is still preparing its read-only index.".to_owned())?,
  );
  let state_dir = launcher_pointer
    .parent()
    .ok_or_else(|| "The active read-only vault state path is invalid.".to_owned())?;
  let commit = super::snapshot::snapshot_commit(state_dir, &launcher)
    .ok_or_else(|| "The active read-only vault snapshot is invalid.".to_owned())?;
  let generation = launcher
    .parent()
    .ok_or_else(|| "The active read-only vault snapshot path is invalid.".to_owned())?;
  let source_root = generation.join("source/library");
  for path in [generation.join("source"), source_root.clone()] {
    let metadata = fs::symlink_metadata(&path)
      .map_err(|_| "The active snapshot has no pristine source tree for rule selection.".to_owned())?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
      return Err("The active snapshot's pristine source tree is invalid.".into());
    }
  }
  let (Some(selector), Some(project_map)) = (selector, project_map) else {
    return Err("Rule selection resources are unavailable in this app installation.".into());
  };
  select_summaries(&source_root, selector, project_map, arguments, &commit)
}

fn is_rule_path(identifier: &str) -> bool {
  matches!(identifier.split('/').next(), Some("public" | "internal" | "private"))
    && identifier.split('/').nth(1) == Some("rules")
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

  #[test]
  fn exact_source_returns_archived_bytes_with_snapshot_version() {
    let (state_dir, launcher, source_path) = temp_snapshot();
    let source = b"---\r\nid: rule-example\r\n---\r\nKeep these bytes.\r\n";
    fs::write(&source_path, source).expect("write archived source");
    let result = read_exact_source(
      &state_dir,
      &launcher,
      &json!({"identifier":"public/rules/example.md","exact_source":true}),
    )
    .expect("exact source is readable");
    assert_eq!(
      result.pointer("/content/0/text").and_then(Value::as_str),
      Some(std::str::from_utf8(source).unwrap())
    );
    assert_eq!(
      result
        .pointer("/structuredContent/snapshot_commit")
        .and_then(Value::as_str),
      Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
    );
    assert_eq!(
      result
        .pointer("/structuredContent/source_sha256")
        .and_then(Value::as_str),
      Some("845f2a446d403e69bda4b6d1d541be8db6f22ebcd107e5ee286b0552a9467f50"),
      "digest should identify the exact archived source bytes"
    );
    fs::remove_dir_all(state_dir).expect("remove isolated snapshot fixture");
  }

  #[test]
  fn exact_source_rejects_a_changed_snapshot_commit() {
    let (state_dir, launcher, source_path) = temp_snapshot();
    fs::write(&source_path, "---\nid: rule-example\n---\nRule text.\n").expect("write archived source");
    let result = read_exact_source(
      &state_dir,
      &launcher,
      &json!({"identifier":"public/rules/example.md","expected_snapshot_commit":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"}),
    );
    assert!(result.is_err_and(|message| message.contains("select rules again")));
    fs::remove_dir_all(state_dir).expect("remove isolated snapshot fixture");
  }

  #[test]
  fn exact_source_rejects_paths_outside_the_archived_vault() {
    let (state_dir, launcher, _) = temp_snapshot();
    let result = read_exact_source(
      &state_dir,
      &launcher,
      &json!({"identifier":"../outside.md","exact_source":true}),
    );
    assert!(result.is_err());
    fs::remove_dir_all(state_dir).expect("remove isolated snapshot fixture");
  }

  #[test]
  fn exact_source_fails_closed_for_snapshots_without_pristine_source() {
    let (state_dir, launcher, _) = temp_snapshot();
    fs::remove_dir_all(launcher.parent().expect("snapshot generation").join("source"))
      .expect("remove pristine source from old-snapshot fixture");
    let result = read_exact_source(
      &state_dir,
      &launcher,
      &json!({"identifier":"public/rules/example.md","exact_source":true}),
    );
    assert!(result.is_err());
    fs::remove_dir_all(state_dir).expect("remove isolated snapshot fixture");
  }

  #[test]
  fn exact_source_is_limited_to_rules_entries() {
    let (state_dir, launcher, _) = temp_snapshot();
    let result = read_exact_source(
      &state_dir,
      &launcher,
      &json!({"identifier":"public/memory/example.md","exact_source":true}),
    );
    assert!(result.is_err());
    fs::remove_dir_all(state_dir).expect("remove isolated snapshot fixture");
  }

  #[cfg(unix)]
  #[test]
  fn exact_source_rejects_symlinked_entries() {
    let (state_dir, launcher, source_path) = temp_snapshot();
    let outside = state_dir.join("outside.md");
    fs::write(&outside, "outside").expect("write outside file");
    std::os::unix::fs::symlink(&outside, &source_path).expect("create entry symlink");
    let result = read_exact_source(
      &state_dir,
      &launcher,
      &json!({"identifier":"public/rules/example.md","exact_source":true}),
    );
    assert!(result.is_err());
    fs::remove_dir_all(state_dir).expect("remove isolated snapshot fixture");
  }

  fn temp_snapshot() -> (PathBuf, PathBuf, PathBuf) {
    let state_dir = temp_state_dir();
    let generation = state_dir.join("source-of-truth-memory.fixture");
    let source_path = generation.join("source/library/public/rules/example.md");
    fs::create_dir_all(source_path.parent().expect("source parent")).expect("create mirror fixture");
    let launcher = generation.join("serve-mcp.sh");
    fs::write(&launcher, "#!/bin/sh\n").expect("write launcher fixture");
    fs::write(generation.join("snapshot.commit"), format!("{}\n", "a".repeat(40))).expect("write commit fixture");
    (state_dir, launcher, source_path)
  }

  #[tokio::test]
  async fn dispatch_routes_exact_source_and_keeps_default_read_passthrough() {
    let (state_dir, launcher, source_path) = temp_snapshot();
    let source = b"---\r\nid: rule-example\r\n---\r\nExact source.\r\n";
    fs::write(&source_path, source).expect("write archived source");
    let launcher_source = r#"#!/usr/bin/env python3
import json, sys
for line in sys.stdin:
    request = json.loads(line)
    request_id = request.get("id")
    if request_id is None:
        continue
    method = request.get("method")
    if method == "initialize":
        result = {"protocolVersion":"2024-11-05"}
    elif method == "tools/list":
        result = {"tools":[{"name":"bm_search"},{"name":"bm_read"}]}
    elif method == "tools/call":
        result = {"content":[{"type":"text","text":json.dumps(request["params"]["arguments"], sort_keys=True)}]}
    else:
        result = {}
    print(json.dumps({"jsonrpc":"2.0","id":request_id,"result":result}), flush=True)
"#;
    fs::write(&launcher, launcher_source).expect("write isolated Basic Memory fixture");
    set_permissions(&launcher, Permissions::from_mode(0o700)).expect("make fixture launcher executable");
    let pointer = state_dir.join("current-launcher");
    fs::write(&pointer, launcher.as_os_str().as_encoded_bytes()).expect("write active launcher pointer");
    let session = Arc::new(Mutex::new(None));
    let (selector, project_map) = selector_resources();

    let exact = dispatch(
      json!({
        "jsonrpc":"2.0",
        "id":1,
        "method":"tools/call",
        "params":{"name":"bm_read","arguments":{"identifier":"public/rules/example.md","exact_source":true}}
      }),
      Arc::clone(&session),
      pointer.clone(),
      selector.clone(),
      project_map.clone(),
    )
    .await
    .expect("exact-source request returns a response");
    assert_eq!(exact.get("id").and_then(Value::as_u64), Some(1));
    assert_eq!(
      exact.pointer("/result/content/0/text").and_then(Value::as_str),
      Some(std::str::from_utf8(source).unwrap())
    );
    assert_eq!(
      exact
        .pointer("/result/structuredContent/source_sha256")
        .and_then(Value::as_str),
      Some("5e5886f34d1e1b02e6d061e0f380e88d76b9a709819c7ea0b57fda1a44c765e2")
    );

    let standard = dispatch(
      json!({
        "jsonrpc":"2.0",
        "id":2,
        "method":"tools/call",
        "params":{"name":"bm_read","arguments":{"identifier":"public/rules/example.md","exact_source":false}}
      }),
      Arc::clone(&session),
      pointer.clone(),
      selector.clone(),
      project_map.clone(),
    )
    .await
    .expect("default bm_read request returns a response");
    assert_eq!(standard.get("id").and_then(Value::as_u64), Some(2));
    assert_eq!(
      serde_json::from_str::<Value>(
        standard
          .pointer("/result/content/0/text")
          .and_then(Value::as_str)
          .expect("Basic Memory text")
      )
      .expect("forwarded arguments are JSON"),
      json!({"identifier":"public/rules/example.md","project":"sot-fixtures"})
    );

    let mismatch = dispatch(
      json!({
        "jsonrpc":"2.0",
        "id":3,
        "method":"tools/call",
        "params":{"name":"bm_read","arguments":{"identifier":"public/rules/example.md","exact_source":true,"expected_snapshot_commit":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"}}
      }),
      Arc::clone(&session),
      pointer.clone(),
      selector.clone(),
      project_map.clone(),
    )
    .await
    .expect("snapshot mismatch returns an error response");
    assert!(
      mismatch
        .pointer("/error/message")
        .and_then(Value::as_str)
        .is_some_and(|message| message.contains("snapshot changed"))
    );
    drop(session);
    fs::remove_dir_all(state_dir).expect("remove isolated snapshot fixture");
  }

  #[tokio::test]
  #[allow(clippy::too_many_lines)]
  async fn rule_selection_returns_summary_then_snapshot_pinned_source() {
    let (state_dir, launcher, source_path) = temp_snapshot();
    let source = "---\nid: rule-example\ntype: rule\nlifecycle: active\nscope: {languages: [rust], projects: [source-of-truth]}\nsummary: Summary only é\n---\n\nFull rule body.\n".as_bytes();
    fs::write(&source_path, source).expect("write archived rule");
    let source_root = launcher.parent().expect("snapshot generation").join("source/library");
    let malformed_memory = source_root.join("public/memory/facts/malformed.md");
    fs::create_dir_all(malformed_memory.parent().expect("memory parent")).expect("create memory fixture");
    fs::write(&malformed_memory, "not rule metadata").expect("write unrelated malformed memory");
    let pointer = state_dir.join("current-launcher");
    fs::write(&pointer, launcher.as_os_str().as_encoded_bytes()).expect("write active launcher pointer");
    let (selector, project_map) = selector_resources();
    let session = Arc::new(Mutex::new(None));

    let request_id = Value::String("x".repeat(10_000));
    let selected = dispatch(
      json!({
        "jsonrpc":"2.0",
        "id":request_id.clone(),
        "method":"tools/call",
        "params":{"name":"sot_rules_select","arguments":{"project":"source-of-truth","language":"rust"}}
      }),
      Arc::clone(&session),
      pointer.clone(),
      selector.clone(),
      project_map.clone(),
    )
    .await
    .expect("selection returns a response");
    assert_eq!(selected.get("id"), Some(&request_id));
    assert_eq!(
      selected
        .pointer("/result/structuredContent/snapshot_commit")
        .and_then(Value::as_str),
      Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
    );
    assert_eq!(
      selected
        .pointer("/result/structuredContent/rules/0/id")
        .and_then(Value::as_str),
      Some("rule-example")
    );
    let summary_content = selected
      .pointer("/result/content/0/text")
      .and_then(Value::as_str)
      .expect("summary text is present");
    assert!(summary_content.contains("Summary only é"));
    assert!(!summary_content.contains("Full rule body"));

    let exact = dispatch(
      json!({
        "jsonrpc":"2.0",
        "id":2,
        "method":"tools/call",
        "params":{"name":"bm_read","arguments":{"identifier":"public/rules/example.md","exact_source":true,"expected_snapshot_commit":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}}
      }),
      Arc::clone(&session),
      pointer.clone(),
      selector.clone(),
      project_map.clone(),
    )
    .await
    .expect("pinned exact read returns a response");
    assert_eq!(
      exact.pointer("/result/content/0/text").and_then(Value::as_str),
      Some(std::str::from_utf8(source).expect("source is UTF-8"))
    );

    let mismatch = dispatch(
      json!({
        "jsonrpc":"2.0",
        "id":3,
        "method":"tools/call",
        "params":{"name":"bm_read","arguments":{"identifier":"public/rules/example.md","exact_source":true,"expected_snapshot_commit":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"}}
      }),
      Arc::clone(&session),
      pointer.clone(),
      selector.clone(),
      project_map.clone(),
    )
    .await
    .expect("snapshot mismatch returns an error response");
    assert!(
      mismatch
        .pointer("/error/message")
        .and_then(Value::as_str)
        .is_some_and(|message| message.contains("snapshot changed"))
    );

    let misplaced_pin = dispatch(
      json!({
        "jsonrpc":"2.0",
        "id":4,
        "method":"tools/call",
        "params":{"name":"bm_read","arguments":{"identifier":"public/rules/example.md","exact_source":false,"expected_snapshot_commit":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}}
      }),
      Arc::clone(&session),
      pointer.clone(),
      selector.clone(),
      project_map.clone(),
    )
    .await
    .expect("misplaced snapshot pin returns an error response");
    assert!(
      misplaced_pin
        .pointer("/error/message")
        .and_then(Value::as_str)
        .is_some_and(|message| message.contains("requires exact_source"))
    );
    fs::remove_dir_all(state_dir).expect("remove isolated snapshot fixture");
  }

  #[tokio::test]
  async fn oversized_unicode_rule_selection_returns_an_error_without_partial_results() {
    let (state_dir, launcher, source_path) = temp_snapshot();
    let rules_dir = source_path.parent().expect("rules directory");
    for index in 0..10 {
      let path = rules_dir.join(format!("large-{index}.md"));
      let summary = "é".repeat(256);
      let source = format!(
        "---\nid: rule-large-{index}\ntype: rule\nlifecycle: active\nscope: {{languages: [rust]}}\nsummary: {summary}\n---\n\nSynthetic rule.\n"
      );
      fs::write(path, source).expect("write oversized selection rule");
    }
    let pointer = state_dir.join("current-launcher");
    fs::write(&pointer, launcher.as_os_str().as_encoded_bytes()).expect("write active launcher pointer");
    let (selector, project_map) = selector_resources();
    let session = Arc::new(Mutex::new(None));

    let response = dispatch(
      json!({
        "jsonrpc":"2.0",
        "id":1,
        "method":"tools/call",
        "params":{"name":"sot_rules_select","arguments":{"project":"source-of-truth","language":"rust"}}
      }),
      Arc::clone(&session),
      pointer,
      selector,
      project_map,
    )
    .await
    .expect("selection returns a JSON-RPC error response");

    assert!(response.get("result").is_none());
    assert_eq!(response.pointer("/error/code").and_then(Value::as_i64), Some(-32000));
    let message = response
      .pointer("/error/message")
      .and_then(Value::as_str)
      .expect("error message");
    assert!(message.contains("8192-byte limit"));
    assert!(message.contains("no matching rules were omitted"));
    assert!(message.contains("only if that still selects every rule needed"));
    let serialized_response = serde_json::to_vec(&response).expect("serialize JSON-RPC response");
    assert!(std::str::from_utf8(&serialized_response).is_ok());

    fs::remove_dir_all(state_dir).expect("remove isolated snapshot fixture");
  }

  #[tokio::test]
  async fn broker_starts_without_optional_selector_resources() {
    let state_dir = temp_state_dir();
    let root = state_dir.join("checkout-without-selector");
    fs::create_dir(&root).expect("create isolated fake checkout");
    let session = Arc::new(Mutex::new(None));
    let (broker, _client) =
      Broker::start(&state_dir, &root, session).expect("broker should start without selector resources");
    assert!(fs::metadata(&broker.socket).is_ok());
    drop(broker);
    fs::remove_dir_all(state_dir).expect("remove isolated fake state");
  }

  #[tokio::test]
  async fn existing_stdio_client_reconnects_after_broker_restart() {
    let state_dir = temp_state_dir();
    let session = Arc::new(Mutex::new(None));
    let root = repository_root();
    let (broker, client) = Broker::start(&state_dir, &root, Arc::clone(&session)).expect("initial broker starts");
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
      Broker::start(&state_dir, &root, session).expect("broker restarts in same state directory");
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
    assert_eq!(names, ["bm_search", "bm_read", "sot_rules_select"]);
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
        .is_some_and(|message| message.contains("Only bm_search, bm_read, and sot_rules_select"))
    );

    drop(input);
    let _ = process.kill().await;
    let _ = process.wait().await;
    drop(restarted);
    let _ = fs::remove_dir_all(state_dir);
  }

  fn temp_state_dir() -> PathBuf {
    static NEXT_ID: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let id = NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path = temp_dir().join(format!("sot broker test {} {id}", std::process::id()));
    fs::create_dir(&path).expect("create isolated test state");
    set_permissions(&path, Permissions::from_mode(0o700)).expect("secure isolated test state");
    path
  }

  fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
      .join("..")
      .canonicalize()
      .expect("resolve repository root")
  }

  fn selector_resources() -> (Option<PathBuf>, Option<PathBuf>) {
    let root = repository_root();
    (
      Some(root.join("build/select-rules.py")),
      Some(root.join("build/rule-projects.json")),
    )
  }
}
