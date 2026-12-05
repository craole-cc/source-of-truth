//! Keeps external stdio clients attached to the active read-only vault session.

use {
  super::{
    MAX_SELECTION_RESULT_BYTES,
    mcp::{
      McpSession,
      SessionSlot,
    },
    rules::select_summaries,
    skills::{
      protocol_result as skill_protocol_result,
      select_summaries as select_skill_summaries,
    },
  },
  crate::__internal::prelude::*,
};

const MAX_REQUEST_BYTES: usize = 3 * 1024 * 1024;

#[derive(Clone)]
struct ResolvedSnapshot {
  state_dir: PathBuf,
  launcher: PathBuf,
  source_root: PathBuf,
  commit: String,
}

#[derive(Clone)]
struct SnapshotContext {
  launcher_pointer: Option<PathBuf>,
  explicit_snapshot: Option<ResolvedSnapshot>,
}

#[derive(Clone)]
struct BrokerRequestContext {
  access: BrokerAccess,
  snapshot: SnapshotContext,
  selector: Option<PathBuf>,
  skills_selector: Option<PathBuf>,
  project_map: Option<PathBuf>,
  #[cfg(test)]
  public_binding: Option<Arc<tests::VerifiedPublicGeneration>>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum BrokerPolicy {
  OwnerVault,
  PublicOnly,
  #[cfg(test)]
  SyntheticPublicSkills,
}

#[derive(Clone)]
struct BrokerAccess {
  policy: BrokerPolicy,
  session: Arc<Mutex<SessionSlot>>,
  public_generation: Option<Arc<tokio::sync::Mutex<PublicGenerationState>>>,
  expected_epoch: u64,
}

#[derive(Clone)]
struct PublicGenerationState {
  archive: super::public_generation::VerifiedPublicArchive,
  snapshot: SnapshotContext,
  epoch: u64,
}

impl BrokerAccess {
  const fn owner_vault(session: Arc<Mutex<SessionSlot>>) -> Self {
    Self {
      policy: BrokerPolicy::OwnerVault,
      session,
      public_generation: None,
      expected_epoch: 0,
    }
  }

  // This activation seam remains unrouted until the fixed public launcher and topology checks
  // exist. Keeping it crate-internal prevents clients from supplying arbitrary sessions.
  #[allow(dead_code)]
  pub(super) fn public_only(
    archive: super::public_generation::VerifiedPublicArchive,
    snapshot: SnapshotContext,
  ) -> StdResult<Self, String> {
    if snapshot.launcher_pointer.is_some() {
      return Err("public-only scope cannot use an active owner launcher pointer".into());
    }
    let resolved = snapshot
      .explicit_snapshot
      .as_ref()
      .ok_or_else(|| "public-only scope requires an explicit verified snapshot".to_owned())?;
    resolved.validate("The public snapshot has no source tree.")?;
    if resolved.commit != archive.commit() || resolved.source_root != archive.source_root() {
      return Err("public-only scope snapshot does not match its verified Git archive".into());
    }
    let mut dedicated_session = SessionSlot::empty();
    dedicated_session.identity = Some(super::mcp::SessionIdentity::new(&resolved.launcher, &resolved.commit));
    Ok(Self {
      policy: BrokerPolicy::PublicOnly,
      session: Arc::new(Mutex::new(dedicated_session)),
      public_generation: Some(Arc::new(tokio::sync::Mutex::new(PublicGenerationState {
        archive,
        snapshot,
        epoch: 0,
      }))),
      expected_epoch: 0,
    })
  }

  #[allow(dead_code)]
  pub(super) async fn refresh_public_only(
    &self,
    archive: super::public_generation::VerifiedPublicArchive,
    snapshot: SnapshotContext,
  ) -> StdResult<Self, String> {
    if self.policy != BrokerPolicy::PublicOnly || snapshot.launcher_pointer.is_some() {
      return Err("public refresh requires an existing explicit public-only scope".into());
    }
    let generation = self
      .public_generation
      .as_ref()
      .ok_or_else(|| "public refresh has no generation binding".to_owned())?;
    let mut active = generation.lock().await;
    if active.epoch != self.expected_epoch {
      return Err("stale public generation epoch".into());
    }
    archive
      .revalidate()
      .await
      .map_err(|_| "candidate public generation could not be revalidated".to_owned())?;
    let candidate = snapshot
      .explicit_snapshot
      .as_ref()
      .ok_or_else(|| "public refresh requires an explicit candidate snapshot".to_owned())?;
    candidate.validate("The refreshed public snapshot has no source tree.")?;
    let current = active
      .snapshot
      .explicit_snapshot
      .as_ref()
      .ok_or_else(|| "active public generation has no explicit snapshot".to_owned())?;
    if candidate.state_dir != current.state_dir
      || candidate.commit != archive.commit()
      || candidate.source_root != archive.source_root()
    {
      return Err("public refresh candidate does not match the dedicated state and verified archive".into());
    }
    let next_epoch = active
      .epoch
      .checked_add(1)
      .ok_or_else(|| "public generation epoch is exhausted".to_owned())?;
    let mut slot = self
      .session
      .lock()
      .map_err(|_| "Public MCP session lock poisoned".to_owned())?;
    // A refresh cannot inherit or accept a caller-provided MCP session. The fixed public
    // launcher boundary is not available yet, so requests requiring MCP fail closed.
    slot.session = None;
    slot.identity = Some(super::mcp::SessionIdentity::new(&candidate.launcher, &candidate.commit));
    drop(slot);
    active.archive = archive;
    active.snapshot = snapshot;
    active.epoch = next_epoch;
    drop(active);
    Ok(Self {
      expected_epoch: next_epoch,
      ..self.clone()
    })
  }

  const fn public_only_scope(&self) -> bool {
    match self.policy {
      BrokerPolicy::PublicOnly => true,
      #[cfg(test)]
      BrokerPolicy::SyntheticPublicSkills => true,
      BrokerPolicy::OwnerVault => false,
    }
  }

  #[cfg(test)]
  const fn synthetic_public_skills(session: Arc<Mutex<SessionSlot>>) -> Self {
    Self {
      policy: BrokerPolicy::SyntheticPublicSkills,
      session,
      public_generation: None,
      expected_epoch: 0,
    }
  }

  fn authorize_request(&self, method: &str, request: &Value, bound_commit: Option<&str>) -> StdResult<(), String> {
    match self.policy {
      BrokerPolicy::OwnerVault => Ok(()),
      BrokerPolicy::PublicOnly => public_only_route_denial(method, request).map_or_else(
        || Self::authorize_public_request(method, request, bound_commit, true),
        |message| Err(message.into()),
      ),
      #[cfg(test)]
      BrokerPolicy::SyntheticPublicSkills => Self::authorize_public_request(method, request, bound_commit, false),
    }
  }

  fn authorize_public_request(
    method: &str,
    request: &Value,
    bound_commit: Option<&str>,
    require_bound_commit: bool,
  ) -> StdResult<(), String> {
    match method {
      "initialize" | "ping" | "tools/list" | "skills/list" | "skills/get" | "resources/list" | "resources/read" => {
        Ok(())
      }
      "tools/call" => {
        let name = request
          .pointer("/params/name")
          .and_then(Value::as_str)
          .unwrap_or_default();
        let arguments = request.pointer("/params/arguments");
        match name {
          "sot_skills_select" => Ok(()),
          "bm_read"
            if arguments.and_then(|arguments| arguments.get("exact_source")) == Some(&Value::Bool(true))
              && arguments
                .and_then(|arguments| arguments.get("identifier"))
                .and_then(Value::as_str)
                .is_some_and(is_public_skill_path)
              && arguments
                .and_then(|arguments| arguments.get("expected_snapshot_commit"))
                .and_then(Value::as_str)
                .is_some_and(|commit| !require_bound_commit || bound_commit.is_some_and(|bound| commit == bound)) =>
          {
            Ok(())
          }
          _ => Err("This synthetic public-skill snapshot does not permit that request.".into()),
        }
      }
      _ => Err("This synthetic public-skill snapshot does not permit that request.".into()),
    }
  }

  fn tool_list(&self) -> Value {
    let mut tools = owner_tool_list();
    if self.public_only_scope() {
      tools
        .as_array_mut()
        .expect("broker tools are stored in an array")
        .retain(|tool| {
          let name = tool.get("name").and_then(Value::as_str);
          if self.policy == BrokerPolicy::PublicOnly {
            name == Some("bm_read")
          } else {
            matches!(name, Some("bm_read" | "sot_skills_select"))
          }
        });
    }
    tools
  }
}

fn public_only_route_denial(method: &str, request: &Value) -> Option<&'static str> {
  match method {
    "skills/list" | "skills/get" | "resources/list" | "resources/read" => {
      Some("public skill and resource routes remain unavailable until their selector and runtime are bound")
    }
    "tools/call" if request.pointer("/params/name").and_then(Value::as_str) == Some("sot_skills_select") => {
      Some("public skill selection is unavailable until selector provenance is bound")
    }
    _ => None,
  }
}

fn owner_tool_list() -> Value {
  json!([
    {"name":"bm_search","description":"Search the read-only Source of Truth vault.","inputSchema":{"type":"object","properties":{"query":{"type":"string"}},"required":["query"]},"annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true}},
    {"name":"bm_read","description":"Read an entry from the read-only Source of Truth vault. Set exact_source=true to return original Markdown bytes from the active archive snapshot, with its commit and SHA-256.","inputSchema":{"type":"object","properties":{"identifier":{"type":"string"},"exact_source":{"type":"boolean","description":"Return exact UTF-8 source from the active archived snapshot for supported rule and public skill paths."},"expected_snapshot_commit":{"type":"string","description":"Reject the read if the active snapshot differs from the commit returned by a selection tool."}},"required":["identifier"]},"annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true}},
    {"name":"sot_rules_select","description":"Select scoped rule summaries from the active read-only vault snapshot. Full rule text is read separately with bm_read exact_source=true and expected_snapshot_commit.","inputSchema":{"type":"object","properties":{"project":{"type":"string","description":"Explicit stable project slug from trusted task/workspace context; never inferred from paths."},"language":{"type":"string"},"path":{"type":"string","description":"Project-relative POSIX source path."},"task":{"type":"string"}},"required":["project"]},"annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true}},
    {"name":"sot_skills_select","description":"List active public standalone skill summaries, optionally matching an exact skill ID, from the active read-only vault snapshot. Read a returned path with bm_read exact_source=true and expected_snapshot_commit.","inputSchema":{"type":"object","properties":{"id":{"type":"string","maxLength":256,"pattern":"^skill-[a-z0-9]+(-[a-z0-9]+)*$"}},"additionalProperties":false},"annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true}}
  ])
}

impl SnapshotContext {
  const fn active_pointer(pointer: PathBuf) -> Self {
    Self {
      launcher_pointer: Some(pointer),
      explicit_snapshot: None,
    }
  }

  fn resolve(&self, source_error: &str) -> StdResult<ResolvedSnapshot, String> {
    if let Some(snapshot) = &self.explicit_snapshot {
      snapshot.validate(source_error)?;
      return Ok(snapshot.clone());
    }
    let pointer = self
      .launcher_pointer
      .as_deref()
      .ok_or_else(|| "The active read-only vault pointer is invalid.".to_owned())?;
    ResolvedSnapshot::from_pointer(pointer, source_error)
  }

  #[cfg(test)]
  fn launcher_for_connect(&self) -> StdResult<PathBuf, String> {
    if let Some(snapshot) = &self.explicit_snapshot {
      snapshot.validate("The explicit snapshot has no source tree.")?;
      return Ok(snapshot.launcher.clone());
    }
    let pointer = self
      .launcher_pointer
      .as_deref()
      .ok_or_else(|| "The active read-only vault pointer is invalid.".to_owned())?;
    let launcher =
      read_to_string(pointer).map_err(|_| "Vault Search is still preparing its read-only index.".to_owned())?;
    let launcher = PathBuf::from(launcher);
    if !launcher.is_absolute() {
      return Err("The active read-only vault launcher path is invalid.".into());
    }
    Ok(launcher)
  }
}

impl ResolvedSnapshot {
  fn from_pointer(pointer: &Path, source_error: &str) -> StdResult<Self, String> {
    let pointer_metadata =
      fs::symlink_metadata(pointer).map_err(|_| "Vault Search is still preparing its read-only index.".to_owned())?;
    if pointer_metadata.file_type().is_symlink() || !pointer_metadata.is_file() {
      return Err("The active read-only vault pointer is invalid.".into());
    }
    let launcher = PathBuf::from(
      read_to_string(pointer).map_err(|_| "Vault Search is still preparing its read-only index.".to_owned())?,
    );
    let state_dir = pointer
      .parent()
      .ok_or_else(|| "The active read-only vault state path is invalid.".to_owned())?;
    Self::from_generation(state_dir, &launcher, source_error)
  }

  fn from_generation(state_dir: &Path, launcher: &Path, source_error: &str) -> StdResult<Self, String> {
    let commit = super::snapshot::snapshot_commit(state_dir, launcher)
      .ok_or_else(|| "The active read-only vault snapshot is invalid.".to_owned())?;
    let generation = launcher
      .parent()
      .ok_or_else(|| "The active read-only vault snapshot path is invalid.".to_owned())?;
    let source_root = generation.join("source/library");
    for path in [generation.join("source"), source_root.clone()] {
      let metadata = fs::symlink_metadata(&path).map_err(|_| source_error.to_owned())?;
      if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err("The active snapshot's pristine source tree is invalid.".into());
      }
    }
    Ok(Self {
      state_dir: state_dir.to_path_buf(),
      launcher: launcher.to_path_buf(),
      source_root,
      commit,
    })
  }

  fn validate(&self, source_error: &str) -> StdResult<(), String> {
    let current = Self::from_generation(&self.state_dir, &self.launcher, source_error)?;
    if current.commit != self.commit || current.source_root != self.source_root {
      return Err("The active read-only vault snapshot is invalid.".into());
    }
    Ok(())
  }

  fn current_commit(&self) -> Option<String> {
    super::snapshot::snapshot_commit(&self.state_dir, &self.launcher)
  }
}

pub(super) struct Broker {
  task: tokio::task::JoinHandle<()>,
  socket: PathBuf,
}

impl Broker {
  pub(super) fn start(
    state_dir: &Path,
    root: &Path,
    session: Arc<Mutex<SessionSlot>>,
  ) -> StdResult<(Self, PathBuf), String> {
    let root = root
      .canonicalize()
      .map_err(|error| format!("could not resolve selector resource root: {error}"))?;
    let selector = trusted_resource(&root, "build/select-rules.py");
    let skills_selector = trusted_resource(&root, "build/select-skills.py");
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
    let task = tokio::spawn(run(
      listener,
      BrokerAccess::owner_vault(session),
      launcher_pointer,
      selector,
      skills_selector,
      project_map,
    ));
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
  access: BrokerAccess,
  launcher: PathBuf,
  selector: Option<PathBuf>,
  skills_selector: Option<PathBuf>,
  project_map: Option<PathBuf>,
) {
  loop {
    match listener.accept().await {
      Ok((stream, _)) => {
        let access = access.clone();
        let launcher = launcher.clone();
        let selector = selector.clone();
        let skills_selector = skills_selector.clone();
        let project_map = project_map.clone();
        tokio::spawn(async move {
          let _ = handle(stream, access, launcher, selector, skills_selector, project_map).await;
        });
      }
      Err(error) => eprintln!("MCP broker accept failed: {error}"),
    }
  }
}

async fn handle(
  stream: UnixStream,
  access: BrokerAccess,
  launcher: PathBuf,
  selector: Option<PathBuf>,
  skills_selector: Option<PathBuf>,
  project_map: Option<PathBuf>,
) -> StdResult<(), String> {
  let (reader, writer) = split(stream);
  serve_mcp_stream(
    reader,
    writer,
    BrokerRequestContext {
      access,
      snapshot: SnapshotContext::active_pointer(launcher),
      selector,
      skills_selector,
      project_map,
      #[cfg(test)]
      public_binding: None,
    },
    Some(1),
  )
  .await
}

async fn serve_mcp_stream<R, W>(
  reader: R,
  mut writer: W,
  context: BrokerRequestContext,
  max_requests: Option<usize>,
) -> StdResult<(), String>
where
  R: AsyncRead + Unpin + Send,
  W: AsyncWrite + Unpin + Send,
{
  let mut reader = TokioBufReader::new(reader);
  let mut pending = Vec::new();
  let mut buffer = [0_u8; 8_192];
  let mut requests = 0;
  loop {
    let request = if let Some(end) = pending.iter().position(|byte| *byte == b'\n') {
      if end + 1 > MAX_REQUEST_BYTES {
        return Err("MCP broker request exceeded the maximum size".into());
      }
      let remaining = pending.split_off(end + 1);
      Some(std::mem::replace(&mut pending, remaining))
    } else {
      if pending.len() > MAX_REQUEST_BYTES {
        return Err("MCP broker request exceeded the maximum size".into());
      }
      let count = reader
        .read(&mut buffer)
        .await
        .map_err(|error| format!("could not read MCP broker request: {error}"))?;
      if count == 0 {
        if pending.is_empty() {
          return Ok(());
        }
        if pending.len() > MAX_REQUEST_BYTES {
          return Err("MCP broker request exceeded the maximum size".into());
        }
        Some(std::mem::take(&mut pending))
      } else {
        pending.extend_from_slice(&buffer[..count]);
        continue;
      }
    };
    let Some(request) = request else {
      continue;
    };
    let response = match serde_json::from_slice::<Value>(&request) {
      Ok(request) => {
        #[cfg(test)]
        if let Some(public_binding) = &context.public_binding {
          match public_binding
            .dispatch(
              request.clone(),
              context.selector.clone(),
              context.skills_selector.clone(),
              context.project_map.clone(),
            )
            .await
          {
            Ok(response) => response,
            Err(error) => Some(json!({
              "jsonrpc":"2.0",
              "id":request.get("id").cloned().unwrap_or(Value::Null),
              "error":{"code":-32001,"message":error}
            })),
          }
        } else {
          dispatch_with_snapshot_context(
            request,
            context.access.clone(),
            context.snapshot.clone(),
            context.selector.clone(),
            context.skills_selector.clone(),
            context.project_map.clone(),
          )
          .await
        }
        #[cfg(not(test))]
        dispatch_with_snapshot_context(
          request,
          context.access.clone(),
          context.snapshot.clone(),
          context.selector.clone(),
          context.skills_selector.clone(),
          context.project_map.clone(),
        )
        .await
      }
      Err(_) => Some(json!({"jsonrpc":"2.0","id":null,"error":{"code":-32700,"message":"Invalid JSON"}})),
    };
    if let Some(response) = response {
      let mut line =
        serde_json::to_vec(&response).map_err(|error| format!("could not encode MCP response: {error}"))?;
      line.push(b'\n');
      writer
        .write_all(&line)
        .await
        .map_err(|error| format!("could not write MCP broker response: {error}"))?;
      writer
        .flush()
        .await
        .map_err(|error| format!("could not flush MCP broker response: {error}"))?;
    }
    requests += 1;
    if max_requests.is_some_and(|limit| requests >= limit) {
      return Ok(());
    }
  }
}

#[cfg(test)]
async fn dispatch(
  request: Value,
  session: Arc<Mutex<SessionSlot>>,
  launcher: PathBuf,
  selector: Option<PathBuf>,
  skills_selector: Option<PathBuf>,
  project_map: Option<PathBuf>,
) -> Option<Value> {
  dispatch_with_snapshot_context(
    request,
    BrokerAccess::owner_vault(session),
    SnapshotContext::active_pointer(launcher),
    selector,
    skills_selector,
    project_map,
  )
  .await
}

async fn dispatch_with_snapshot_context(
  request: Value,
  access: BrokerAccess,
  snapshot: SnapshotContext,
  selector: Option<PathBuf>,
  skills_selector: Option<PathBuf>,
  project_map: Option<PathBuf>,
) -> Option<Value> {
  if access.policy == BrokerPolicy::PublicOnly {
    let _request_id = request.get("id")?;
    let request_id = request.get("id").cloned();
    let method = request.get("method").and_then(Value::as_str).unwrap_or_default();
    let denied_public_route = public_only_route_denial(method, &request);
    if let (Some(id), Some(message)) = (request_id.clone(), denied_public_route) {
      return Some(json!({"jsonrpc":"2.0","id":id,"error":{"code":-32000,"message":message}}));
    }
    let Some(generation) = access.public_generation.clone() else {
      return request_id.map(|id| json!({"jsonrpc":"2.0","id":id,"error":{"code":-32001,"message":"public generation binding is unavailable"}}));
    };
    let generation = generation.lock().await;
    if generation.epoch != access.expected_epoch {
      return request_id
        .map(|id| json!({"jsonrpc":"2.0","id":id,"error":{"code":-32001,"message":"stale public generation epoch"}}));
    }
    if generation.archive.revalidate().await.is_err() {
      return request_id.map(|id| json!({"jsonrpc":"2.0","id":id,"error":{"code":-32001,"message":"verified public generation became stale or could not be revalidated"}}));
    }
    let Some(bound_snapshot) = generation.snapshot.explicit_snapshot.as_ref() else {
      return request_id.map(|id| json!({"jsonrpc":"2.0","id":id,"error":{"code":-32001,"message":"public generation has no explicit snapshot"}}));
    };
    if bound_snapshot
      .validate("The bound public snapshot has no source tree.")
      .is_err()
    {
      return request_id.map(|id| json!({"jsonrpc":"2.0","id":id,"error":{"code":-32001,"message":"bound public snapshot is stale or invalid"}}));
    }
    let Some(request_snapshot) = snapshot.explicit_snapshot.as_ref() else {
      return request_id.map(|id| json!({"jsonrpc":"2.0","id":id,"error":{"code":-32001,"message":"public requests require an explicit snapshot"}}));
    };
    if snapshot.launcher_pointer.is_some()
      || request_snapshot.state_dir != bound_snapshot.state_dir
      || request_snapshot.launcher != bound_snapshot.launcher
      || request_snapshot.source_root != bound_snapshot.source_root
      || request_snapshot.commit != bound_snapshot.commit
    {
      return request_id.map(|id| json!({"jsonrpc":"2.0","id":id,"error":{"code":-32001,"message":"request snapshot does not match the bound public generation"}}));
    }
    let response = dispatch_with_authorized_scope(
      request,
      access,
      generation.snapshot.clone(),
      (Some(bound_snapshot.commit.as_str()), Some(generation.archive.clone())),
      selector,
      skills_selector,
      project_map,
    )
    .await;
    // Keep the generation lock through the request so refresh cannot replace the binding
    // between validation and dispatch.
    drop(generation);
    return response;
  }
  #[cfg(test)]
  let synthetic_commit = snapshot
    .explicit_snapshot
    .as_ref()
    .map(|snapshot| snapshot.commit.clone());
  #[cfg(not(test))]
  let synthetic_commit: Option<String> = None;
  dispatch_with_authorized_scope(
    request,
    access,
    snapshot,
    (synthetic_commit.as_deref(), None),
    selector,
    skills_selector,
    project_map,
  )
  .await
}

async fn dispatch_with_authorized_scope(
  request: Value,
  access: BrokerAccess,
  snapshot: SnapshotContext,
  binding: (Option<&str>, Option<super::public_generation::VerifiedPublicArchive>),
  selector: Option<PathBuf>,
  skills_selector: Option<PathBuf>,
  project_map: Option<PathBuf>,
) -> Option<Value> {
  let (bound_commit, public_archive) = binding;
  let id = request.get("id")?.clone();
  let method = request.get("method").and_then(Value::as_str).unwrap_or_default();
  if let Err(error) = access.authorize_request(method, &request, bound_commit) {
    return Some(json!({"jsonrpc":"2.0","id":id,"error":{"code":-32000,"message":error}}));
  }
  if access.policy == BrokerPolicy::PublicOnly && public_archive.is_none() {
    return Some(
      json!({"jsonrpc":"2.0","id":id,"error":{"code":-32000,"message":"The verified public archive is unavailable."}}),
    );
  }
  let result = match method {
    "initialize" if access.policy == BrokerPolicy::PublicOnly => Ok(json!({
      "protocolVersion":"2024-11-05",
      "capabilities":{"tools":{"listChanged":false}},
      "serverInfo":{"name":"source-of-truth-vault","version":"0.1.0"}
    })),
    "initialize" => Ok(json!({
      "protocolVersion":"2024-11-05",
      "capabilities":{
        "tools":{"listChanged":false},
        "resources":{"listChanged":false},
        "extensions":{"io.modelcontextprotocol/skills":{}}
      },
      "serverInfo":{"name":"source-of-truth-vault","version":"0.1.0"}
    })),
    "skills/list" | "skills/get" | "resources/list" | "resources/read" => {
      dispatch_skill_protocol_request(
        method,
        request.get("params").cloned().unwrap_or_else(|| json!({})),
        Arc::clone(&access.session),
        snapshot.clone(),
        skills_selector,
      )
      .await
    }
    "tools/list" => Ok(json!({"tools":access.tool_list()})),
    "tools/call" => {
      dispatch_tool_request(
        request.get("params").cloned().unwrap_or_default(),
        Arc::clone(&access.session),
        snapshot,
        selector,
        skills_selector,
        project_map,
        (access.policy != BrokerPolicy::PublicOnly, public_archive),
      )
      .await
    }
    "ping" => Ok(json!({})),
    _ => Err(format!("Unsupported MCP method: {method}")),
  };
  Some(match result {
    Ok(result)
      if method == "tools/call"
        && request
          .pointer("/params/name")
          .and_then(Value::as_str)
          .is_some_and(|name| matches!(name, "sot_rules_select" | "sot_skills_select")) =>
    {
      if request.pointer("/params/name").and_then(Value::as_str) == Some("sot_skills_select") {
        bounded_skill_selection_response(&id, &result)
      } else {
        bounded_rule_selection_response(&id, &result)
      }
    }
    Ok(result) => json!({"jsonrpc":"2.0","id":id,"result":result}),
    Err(message) => {
      let code = if message.starts_with("invalid params:") {
        -32602
      } else if message.starts_with("stale snapshot:") {
        -32001
      } else {
        -32000
      };
      json!({"jsonrpc":"2.0","id":id,"error":{"code":code,"message":message}})
    }
  })
}

async fn dispatch_skill_protocol_request(
  method: &str,
  params: Value,
  session: Arc<Mutex<SessionSlot>>,
  snapshot: SnapshotContext,
  skills_selector: Option<PathBuf>,
) -> StdResult<Value, String> {
  let requested_uri = params.get("uri").and_then(Value::as_str).map(str::to_owned);
  let invalid_params = match method {
    "skills/list" | "resources/list" => params.as_object().is_none_or(|object| !object.is_empty()),
    "skills/get" | "resources/read" => requested_uri.is_none(),
    _ => false,
  };
  if invalid_params {
    return Err("invalid params: skill protocol request has invalid arguments".into());
  }
  let method = method.to_owned();
  tokio::task::spawn_blocking(move || {
    call_skill_protocol(
      &session,
      &snapshot,
      skills_selector.as_deref(),
      &method,
      requested_uri.as_deref(),
    )
  })
  .await
  .unwrap_or_else(|_| Err("Skill protocol request did not complete.".to_owned()))
}

async fn dispatch_tool_request(
  params: Value,
  session: Arc<Mutex<SessionSlot>>,
  snapshot: SnapshotContext,
  selector: Option<PathBuf>,
  skills_selector: Option<PathBuf>,
  project_map: Option<PathBuf>,
  scope: (bool, Option<super::public_generation::VerifiedPublicArchive>),
) -> StdResult<Value, String> {
  let (allow_reconnect, public_archive) = scope;
  let name = params
    .get("name")
    .and_then(Value::as_str)
    .unwrap_or_default()
    .to_owned();
  let exact_source =
    name == "bm_read" && params.pointer("/arguments/exact_source").and_then(Value::as_bool) == Some(true);
  let expected_snapshot = name == "bm_read" && params.pointer("/arguments/expected_snapshot_commit").is_some();
  let public_skill_source = params
    .pointer("/arguments/identifier")
    .and_then(Value::as_str)
    .is_some_and(is_public_skill_path);
  if name == "sot_rules_select" {
    let arguments = fixed_project_arguments(&name, params.get("arguments").cloned().unwrap_or_default());
    let snapshot = snapshot.clone();
    tokio::task::spawn_blocking(move || {
      call_rules_select(
        &session,
        &snapshot,
        selector.as_deref(),
        project_map.as_deref(),
        &arguments,
      )
    })
    .await
    .unwrap_or_else(|_| Err("Rule selection did not complete.".to_owned()))
  } else if name == "sot_skills_select" {
    let snapshot = snapshot.clone();
    tokio::task::spawn_blocking(move || {
      call_skills_select(&session, &snapshot, skills_selector.as_deref(), params.get("arguments"))
    })
    .await
    .unwrap_or_else(|_| Err("Skill selection did not complete.".to_owned()))
  } else if exact_source && public_skill_source && !expected_snapshot {
    Err("public skill exact_source requires expected_snapshot_commit from sot_skills_select".to_owned())
  } else if name == "bm_read" && expected_snapshot && !exact_source {
    Err("expected_snapshot_commit requires exact_source: true".to_owned())
  } else if matches!(name.as_str(), "bm_search" | "bm_read") {
    let arguments = fixed_project_arguments(&name, params.get("arguments").cloned().unwrap_or_default());
    let result = tokio::task::spawn_blocking(move || {
      if exact_source {
        if public_skill_source {
          return call_exact_skill_source(&session, &snapshot, &arguments, skills_selector.as_deref());
        }
        return call_exact_source(&session, &snapshot, &arguments);
      }
      let mut session = session
        .lock()
        .map_err(|_| "Vault MCP session lock poisoned".to_owned())?;
      let snapshot = pin_snapshot(
        &mut session,
        &snapshot,
        "The active snapshot has no pristine source tree for tool delivery.",
      )?;
      let mut arguments = arguments;
      if name == "bm_read"
        && let Some(arguments) = arguments.as_object_mut()
      {
        arguments.remove("exact_source");
        arguments.remove("expected_snapshot_commit");
      }
      let result = call_active_tool(&mut session, &snapshot, &name, &arguments, allow_reconnect);
      drop(session);
      result
    })
    .await
    .unwrap_or_else(|error| Err(format!("MCP tool request failed: {error}")))?;
    if exact_source
      && public_skill_source
      && let Some(public_archive) = public_archive
    {
      let identifier = params
        .pointer("/arguments/identifier")
        .and_then(Value::as_str)
        .ok_or_else(|| "exact public source path is missing".to_owned())?;
      let public_path = identifier
        .strip_prefix("public/")
        .ok_or_else(|| "exact public source path is invalid".to_owned())?;
      let body = result
        .pointer("/content/0/text")
        .and_then(Value::as_str)
        .ok_or_else(|| "exact public source response has no text body".to_owned())?;
      public_archive
        .verify_public_entry(public_path, body.as_bytes())
        .await
        .map_err(|_| "served public source differs from the verified Git manifest".to_owned())?;
    }
    Ok(result)
  } else {
    Err(
      "Only bm_search, bm_read, sot_rules_select, and sot_skills_select are exposed by the read-only vault connection."
        .to_owned(),
    )
  }
}

fn call_skill_protocol(
  session: &Mutex<SessionSlot>,
  context: &SnapshotContext,
  selector: Option<&Path>,
  method: &str,
  requested_uri: Option<&str>,
) -> StdResult<Value, String> {
  let mut active = session
    .lock()
    .map_err(|_| "Vault MCP session lock poisoned".to_owned())?;
  let snapshot = pin_snapshot(
    &mut active,
    context,
    "The active snapshot has no pristine source tree for skill delivery.",
  )?;
  let selector =
    selector.ok_or_else(|| "Skill selection resources are unavailable in this app installation.".to_owned())?;
  let result = skill_protocol_result(&snapshot.source_root, selector, &snapshot.commit, method, requested_uri)?;
  if snapshot.current_commit().as_deref() != Some(snapshot.commit.as_str()) {
    return Err("stale snapshot: active vault snapshot changed while serving the skill resource".into());
  }
  drop(active);
  Ok(result)
}

fn bounded_rule_selection_response(id: &Value, result: &Value) -> Value {
  let serialized_size = serde_json::to_vec(result).map_or(usize::MAX, |serialized| serialized.len());
  if serialized_size <= MAX_SELECTION_RESULT_BYTES {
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

fn bounded_skill_selection_response(id: &Value, result: &Value) -> Value {
  let serialized_size = serde_json::to_vec(result).map_or(usize::MAX, |serialized| serialized.len());
  if serialized_size <= MAX_SELECTION_RESULT_BYTES {
    return json!({"jsonrpc":"2.0","id":id,"result":result});
  }

  json!({
    "jsonrpc":"2.0",
    "id":id,
    "error":{
      "code":-32000,
      "message":"Skill selection result exceeds the 8192-byte limit; no matching skills were omitted. The current result cannot be delivered within this limit."
    }
  })
}

fn call_exact_source(
  session: &Mutex<SessionSlot>,
  context: &SnapshotContext,
  arguments: &Value,
) -> StdResult<Value, String> {
  // Refresh retires old generations only after replacing the session under
  // this same lock, so an in-flight exact read can finish from its generation.
  let mut active = session
    .lock()
    .map_err(|_| "Vault MCP session lock poisoned".to_owned())?;
  let snapshot = pin_snapshot(
    &mut active,
    context,
    "The requested path is not present in the active archived vault.",
  )?;
  let result = read_exact_source_snapshot(&snapshot, arguments);
  drop(active);
  result
}

fn call_exact_skill_source(
  session: &Mutex<SessionSlot>,
  context: &SnapshotContext,
  arguments: &Value,
  selector: Option<&Path>,
) -> StdResult<Value, String> {
  let mut active = session
    .lock()
    .map_err(|_| "Vault MCP session lock poisoned".to_owned())?;
  let snapshot = pin_snapshot(
    &mut active,
    context,
    "The active snapshot has no pristine source tree for skill delivery.",
  )?;
  let expected = arguments
    .get("expected_snapshot_commit")
    .and_then(Value::as_str)
    .ok_or_else(|| "public skill exact_source requires expected_snapshot_commit from sot_skills_select".to_owned())?;
  if expected != snapshot.commit {
    return Err("The active snapshot changed after selection; select again.".into());
  }
  let identifier = arguments
    .get("identifier")
    .and_then(Value::as_str)
    .ok_or_else(|| "exact_source requires an entry path from bm_search".to_owned())?;
  super::snapshot::validate_vault_path(identifier)?;
  let selector =
    selector.ok_or_else(|| "Skill selection resources are unavailable in this app installation.".to_owned())?;
  let selection = select_skill_summaries(
    &snapshot.source_root,
    selector,
    &snapshot.commit,
    None,
    Some(identifier),
  )?;
  let selected = selection
    .pointer("/structuredContent/skills")
    .and_then(Value::as_array)
    .is_some_and(|skills| {
      skills
        .iter()
        .any(|skill| skill.get("path").and_then(Value::as_str) == Some(identifier))
    });
  if !selected {
    return Err("requested path is not an active public skill".into());
  }
  let result = read_exact_source_snapshot(&snapshot, arguments);
  drop(active);
  result
}

#[cfg(test)]
fn read_exact_source(state_dir: &Path, launcher: &Path, arguments: &Value) -> StdResult<Value, String> {
  let snapshot = ResolvedSnapshot::from_generation(
    state_dir,
    launcher,
    "The requested path is not present in the active archived vault.",
  )?;
  read_exact_source_snapshot(&snapshot, arguments)
}

fn read_exact_source_snapshot(snapshot: &ResolvedSnapshot, arguments: &Value) -> StdResult<Value, String> {
  if snapshot.current_commit().as_deref() != Some(snapshot.commit.as_str()) {
    return Err("The active read-only vault snapshot is invalid.".into());
  }
  let identifier = arguments
    .get("identifier")
    .and_then(Value::as_str)
    .ok_or_else(|| "exact_source requires an entry path from bm_search".to_owned())?;
  super::snapshot::validate_vault_path(identifier)?;
  if !is_exact_source_path(identifier) {
    return Err("exact_source is limited to Markdown entries under visibility-level rules or public skills.".into());
  }
  if let Some(expected) = arguments.get("expected_snapshot_commit") {
    let expected = expected
      .as_str()
      .ok_or_else(|| "expected_snapshot_commit must be a snapshot commit string".to_owned())?;
    if expected != snapshot.commit {
      return Err("The active snapshot changed after selection; select again.".into());
    }
  }
  let generation = snapshot
    .launcher
    .parent()
    .ok_or_else(|| "The active read-only vault snapshot path is invalid.".to_owned())?;
  let source_root = &snapshot.source_root;
  let source_path = source_root.join(identifier);
  for base in [generation.join("source"), source_root.clone()] {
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
  let bytes = super::skills::read_snapshot_file(&root, Path::new(identifier), super::MAX_ENTRY_BYTES)?;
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
    "structuredContent": {"source_sha256":sha256,"snapshot_commit":snapshot.commit}
  }))
}

fn call_rules_select(
  session: &Mutex<SessionSlot>,
  context: &SnapshotContext,
  selector: Option<&Path>,
  project_map: Option<&Path>,
  arguments: &Value,
) -> StdResult<Value, String> {
  let mut active = session
    .lock()
    .map_err(|_| "Vault MCP session lock poisoned".to_owned())?;
  let snapshot = pin_snapshot(
    &mut active,
    context,
    "The active snapshot has no pristine source tree for rule selection.",
  )?;
  let (Some(selector), Some(project_map)) = (selector, project_map) else {
    return Err("Rule selection resources are unavailable in this app installation.".into());
  };
  let result = select_summaries(
    &snapshot.source_root,
    selector,
    project_map,
    arguments,
    &snapshot.commit,
  );
  drop(active);
  result
}

fn call_skills_select(
  session: &Mutex<SessionSlot>,
  context: &SnapshotContext,
  selector: Option<&Path>,
  arguments: Option<&Value>,
) -> StdResult<Value, String> {
  let invalid = || "sot_skills_select accepts only a valid exact id; visibility is fixed to public".to_owned();
  let skill_id = if let Some(arguments) = arguments {
    let object = arguments.as_object().ok_or_else(invalid)?;
    if object.keys().any(|key| key != "id") {
      return Err(invalid());
    }
    match object.get("id") {
      None => None,
      Some(value) => {
        let id = value.as_str().ok_or_else(invalid)?;
        let valid = id.len() <= 256
          && id.strip_prefix("skill-").is_some_and(|suffix| {
            suffix.split('-').all(|part| {
              !part.is_empty()
                && part
                  .bytes()
                  .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
            })
          });
        if !valid {
          return Err(invalid());
        }
        Some(id)
      }
    }
  } else {
    None
  };
  let mut active = session
    .lock()
    .map_err(|_| "Vault MCP session lock poisoned".to_owned())?;
  let snapshot = pin_snapshot(
    &mut active,
    context,
    "The active snapshot has no pristine source tree for skill selection.",
  )?;
  let selector =
    selector.ok_or_else(|| "Skill selection resources are unavailable in this app installation.".to_owned())?;
  let result = select_skill_summaries(&snapshot.source_root, selector, &snapshot.commit, skill_id, None);
  drop(active);
  result
}

fn is_rule_path(identifier: &str) -> bool {
  matches!(identifier.split('/').next(), Some("public" | "internal" | "private"))
    && identifier.split('/').nth(1) == Some("rules")
}

fn is_exact_source_path(identifier: &str) -> bool {
  is_rule_path(identifier) || is_public_skill_path(identifier)
}

fn is_public_skill_path(identifier: &str) -> bool {
  identifier.split('/').next() == Some("public") && identifier.split('/').nth(1) == Some("skills")
}

fn pin_snapshot(
  slot: &mut SessionSlot,
  context: &SnapshotContext,
  source_error: &str,
) -> StdResult<ResolvedSnapshot, String> {
  let snapshot = context.resolve(source_error)?;
  if let Some(identity) = &slot.identity {
    if !identity.matches(&snapshot.launcher, &snapshot.commit) {
      return Err("stale snapshot: the active vault snapshot changed before the request was pinned".into());
    }
  } else {
    if slot.session.is_some() {
      return Err("stale snapshot: the active MCP session has no verified snapshot identity".into());
    }
    slot.identity = Some(super::mcp::SessionIdentity::new(&snapshot.launcher, &snapshot.commit));
  }
  Ok(snapshot)
}

fn call_active_tool(
  active: &mut SessionSlot,
  snapshot: &ResolvedSnapshot,
  name: &str,
  arguments: &Value,
  allow_reconnect: bool,
) -> StdResult<Value, String> {
  if !active
    .identity
    .as_ref()
    .is_some_and(|identity| identity.matches(&snapshot.launcher, &snapshot.commit))
  {
    return Err("stale snapshot: the MCP session is bound to a different vault snapshot".into());
  }
  if active.session.is_none() {
    if !allow_reconnect {
      return Err("dedicated public MCP launcher is unavailable; session requests fail closed".into());
    }
    active.session = Some(connect_to_snapshot(snapshot)?);
  }
  let result = active
    .session
    .as_ref()
    .expect("active MCP session was just created")
    .call_tool(name, arguments);
  if let Err(error) = &result
    && transport_error(error)
  {
    active.session = None;
    if !allow_reconnect {
      return Err("dedicated public MCP session failed; reconnect is unavailable".into());
    }
    active.session = Some(connect_to_snapshot(snapshot)?);
    return active
      .session
      .as_ref()
      .expect("active MCP session was just reconnected")
      .call_tool(name, arguments);
  }
  result
}

fn connect_to_snapshot(snapshot: &ResolvedSnapshot) -> StdResult<McpSession, String> {
  if snapshot.current_commit().as_deref() != Some(snapshot.commit.as_str()) {
    return Err("stale snapshot: the pinned vault snapshot is no longer available".into());
  }
  McpSession::connect(&snapshot.launcher)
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
    std::os::unix::fs::symlink,
    tokio::{
      io::{
        AsyncBufReadExt,
        AsyncWriteExt,
      },
      process::{
        Child as TokioChild,
        ChildStdin as TokioChildStdin,
        ChildStdout as TokioChildStdout,
      },
      time::timeout,
    },
  };

  const MAX_PUBLIC_VERIFIER_OUTPUT_BYTES: usize = 128 * 1024;

  #[derive(Clone)]
  struct TrustedPublicInputs {
    repository: PathBuf,
    commit: String,
    vault_path: String,
    state_dir: PathBuf,
    generation: PathBuf,
    launcher: PathBuf,
    source_root: PathBuf,
    mirror_root: PathBuf,
    manifest: PathBuf,
  }

  #[derive(Clone)]
  struct TrustedVerifierRuntime {
    interpreter: PathBuf,
    resource_root: PathBuf,
    git_executable: PathBuf,
    home: PathBuf,
    timeout: Duration,
  }

  #[derive(Clone)]
  pub(super) struct VerifiedPublicGeneration {
    access: BrokerAccess,
    archive: super::super::public_generation::VerifiedPublicArchive,
    snapshot: SnapshotContext,
    manifest: PathBuf,
    inputs: TrustedPublicInputs,
    epoch: u64,
    active_epoch: Arc<tokio::sync::Mutex<u64>>,
    dispatch_pause: Option<Arc<PublicDispatchPause>>,
    refresh_waiting: Option<Arc<tokio::sync::Notify>>,
  }

  #[cfg(test)]
  struct PublicDispatchPause {
    entered: tokio::sync::Notify,
    release: tokio::sync::Notify,
  }

  impl VerifiedPublicGeneration {
    fn at_active_pointer(&self, pointer: PathBuf) -> Self {
      let mut context = self.clone();
      context.snapshot = SnapshotContext::active_pointer(pointer);
      context
    }

    fn request_context(
      &self,
      selector: Option<PathBuf>,
      skills_selector: Option<PathBuf>,
      project_map: Option<PathBuf>,
    ) -> BrokerRequestContext {
      BrokerRequestContext {
        access: self.access.clone(),
        snapshot: self.snapshot.clone(),
        selector,
        skills_selector,
        project_map,
        public_binding: Some(Arc::new(self.clone())),
      }
    }

    async fn refresh_after_install(
      &self,
      mut next: Self,
      service: &VaultService,
      launcher: PathBuf,
      commit: String,
      session: McpSession,
      public_session: Arc<Mutex<SessionSlot>>,
    ) -> StdResult<Self, String> {
      if !Arc::ptr_eq(&self.access.session, &public_session) {
        return Err("public refresh cannot rebind its dedicated session slot".into());
      }
      if next.inputs.state_dir != self.inputs.state_dir {
        return Err("public refresh cannot change the snapshot state directory".into());
      }
      if launcher != next.inputs.launcher || commit != next.inputs.commit {
        return Err("public refresh inputs do not match the verified candidate generation".into());
      }
      next.revalidate_generation().await?;
      if let Some(waiting) = &self.refresh_waiting {
        waiting.notify_one();
      }
      let mut epoch = self.active_epoch.lock().await;
      if *epoch != self.epoch {
        return Err("stale public generation epoch".into());
      }
      let refreshed_epoch = epoch
        .checked_add(1)
        .ok_or_else(|| "public generation epoch is exhausted".to_owned())?;
      let candidate = next
        .snapshot
        .resolve("The refreshed public snapshot has no source tree.")?;
      if candidate.launcher != launcher || candidate.commit != commit {
        return Err("public refresh inputs differ from the verified candidate snapshot".into());
      }
      service.test_refresh_public_session(launcher, commit, session)?;
      next.snapshot = self.snapshot.clone();
      *epoch = refreshed_epoch;
      next.epoch = refreshed_epoch;
      next.active_epoch = Arc::clone(&self.active_epoch);
      next.access = BrokerAccess::synthetic_public_skills(public_session);
      next.dispatch_pause = None;
      drop(epoch);
      Ok(next)
    }

    async fn revalidate_generation(&self) -> StdResult<(), String> {
      self
        .archive
        .revalidate()
        .await
        .map_err(|_| "verified public generation became stale or could not be revalidated".to_owned())?;
      let snapshot = self
        .snapshot
        .resolve("The verified public generation has no source tree.")?;
      if snapshot.commit != self.inputs.commit || snapshot.source_root != self.inputs.source_root {
        return Err("verified public generation no longer matches its trusted inputs".into());
      }
      Ok(())
    }

    pub(super) async fn dispatch(
      &self,
      request: Value,
      selector: Option<PathBuf>,
      skills_selector: Option<PathBuf>,
      project_map: Option<PathBuf>,
    ) -> StdResult<Option<Value>, String> {
      let epoch = self.active_epoch.lock().await;
      if *epoch != self.epoch {
        return Err("stale public generation epoch".into());
      }
      self.revalidate_generation().await?;
      if let Some(pause) = &self.dispatch_pause {
        pause.entered.notify_one();
        pause.release.notified().await;
      }
      let response = dispatch_with_snapshot_context(
        request,
        self.access.clone(),
        self.snapshot.clone(),
        selector,
        skills_selector,
        project_map,
      )
      .await;
      drop(epoch);
      Ok(response)
    }
  }

  struct CapturedVerifierOutput {
    bytes: Vec<u8>,
    truncated: bool,
  }

  async fn construct_verified_public_generation(
    inputs: &TrustedPublicInputs,
    runtime: &TrustedVerifierRuntime,
  ) -> StdResult<VerifiedPublicGeneration, String> {
    validate_verifier_inputs(inputs, runtime)?;
    let archive = verify_public_archive_inputs(inputs, runtime).await?;

    let snapshot = ResolvedSnapshot::from_generation(
      &inputs.state_dir,
      &inputs.launcher,
      "The verified public generation has no source tree.",
    )?;
    if snapshot.commit != inputs.commit || snapshot.source_root != inputs.source_root {
      return Err("verified public generation does not match its trusted commit and source root".into());
    }
    Ok(VerifiedPublicGeneration {
      access: BrokerAccess::synthetic_public_skills(Arc::new(Mutex::new(SessionSlot::empty()))),
      archive,
      snapshot: SnapshotContext {
        launcher_pointer: None,
        explicit_snapshot: Some(snapshot),
      },
      manifest: inputs.manifest.clone(),
      inputs: inputs.clone(),
      epoch: 0,
      active_epoch: Arc::new(tokio::sync::Mutex::new(0)),
      dispatch_pause: None,
      refresh_waiting: None,
    })
  }

  async fn verify_public_archive_inputs(
    inputs: &TrustedPublicInputs,
    runtime: &TrustedVerifierRuntime,
  ) -> StdResult<super::super::public_generation::VerifiedPublicArchive, String> {
    let spec = super::super::public_generation::PublicArchiveSpec::explicit(
      inputs.repository.clone(),
      inputs.commit.clone(),
      inputs.vault_path.clone(),
      inputs.source_root.clone(),
      inputs.mirror_root.clone(),
      inputs.manifest.clone(),
    )
    .map_err(|error| error.to_string())?;
    let runtime = super::super::public_generation::PublicVerifierRuntime::explicit(
      runtime.interpreter.clone(),
      runtime.resource_root.clone(),
      runtime.git_executable.clone(),
      runtime.home.clone(),
      runtime.timeout,
    )
    .map_err(|error| error.to_string())?;
    let verified = super::super::public_generation::VerifiedPublicArchive::verify(spec, runtime)
      .await
      .map_err(|error| error.to_string())?;
    if verified.commit() != inputs.commit {
      return Err("verified public archive commit did not match explicit input".into());
    }
    Ok(verified)
  }

  fn validate_verifier_inputs(inputs: &TrustedPublicInputs, runtime: &TrustedVerifierRuntime) -> StdResult<(), String> {
    for (label, path) in [
      ("repository", inputs.repository.as_path()),
      ("generation state", inputs.state_dir.as_path()),
      ("generation", inputs.generation.as_path()),
      ("launcher", inputs.launcher.as_path()),
      ("public source", inputs.source_root.as_path()),
      ("public mirror", inputs.mirror_root.as_path()),
      ("manifest", inputs.manifest.as_path()),
      ("interpreter", runtime.interpreter.as_path()),
      ("trusted resource root", runtime.resource_root.as_path()),
      ("Git executable", runtime.git_executable.as_path()),
      ("runtime home", runtime.home.as_path()),
    ] {
      if !path.is_absolute() {
        return Err(format!("trusted public {label} path must be absolute"));
      }
    }
    if runtime.timeout.is_zero() || runtime.timeout > Duration::from_secs(30) {
      return Err("trusted public verifier timeout must be between 0 and 30 seconds".into());
    }
    if fs::read_dir(&runtime.home)
      .map_err(|error| format!("could not inspect isolated public verifier home: {error}"))?
      .next()
      .is_some()
    {
      return Err("trusted public verifier home must be empty".into());
    }
    for (label, path, directory) in [
      ("repository", inputs.repository.as_path(), true),
      ("generation state", inputs.state_dir.as_path(), true),
      ("generation", inputs.generation.as_path(), true),
      ("launcher", inputs.launcher.as_path(), false),
      ("public source", inputs.source_root.as_path(), true),
      ("public mirror", inputs.mirror_root.as_path(), true),
      ("manifest", inputs.manifest.as_path(), false),
      ("interpreter", runtime.interpreter.as_path(), false),
      ("trusted resource root", runtime.resource_root.as_path(), true),
      ("Git executable", runtime.git_executable.as_path(), false),
      ("runtime home", runtime.home.as_path(), true),
    ] {
      let metadata =
        fs::symlink_metadata(path).map_err(|error| format!("could not inspect trusted public {label}: {error}"))?;
      if metadata.file_type().is_symlink() || (directory && !metadata.is_dir()) || (!directory && !metadata.is_file()) {
        return Err(format!("trusted public {label} has an unsupported file type"));
      }
    }
    if inputs.generation.parent() != Some(inputs.state_dir.as_path())
      || inputs
        .generation
        .file_name()
        .and_then(OsStr::to_str)
        .is_none_or(|name| !name.starts_with("source-of-truth-memory."))
      || inputs.launcher != inputs.generation.join("serve-mcp.sh")
      || inputs.source_root != inputs.generation.join("source/library")
      || inputs.mirror_root != inputs.generation.join("mirror/library")
      || inputs.manifest != inputs.generation.join("public.manifest.json")
    {
      return Err(
        "trusted public source, mirror, manifest, and launcher paths do not describe one explicit generation".into(),
      );
    }
    if !runtime
      .interpreter
      .metadata()
      .is_ok_and(|metadata| metadata.permissions().mode() & 0o111 != 0)
      || !runtime
        .git_executable
        .metadata()
        .is_ok_and(|metadata| metadata.permissions().mode() & 0o111 != 0)
    {
      return Err("trusted public interpreter and Git executable must be executable".into());
    }
    Ok(())
  }

  async fn run_public_verifier(
    inputs: &TrustedPublicInputs,
    runtime: &TrustedVerifierRuntime,
    manifest_mode: &str,
  ) -> StdResult<VerifierOutput, String> {
    let output = run_verifier_process(
      inputs,
      runtime,
      manifest_mode,
      &runtime.resource_root.join("build/verify-public-archive.py"),
    )
    .await?;
    if output.stdout.truncated || output.stderr.truncated {
      return Err("test verifier output exceeded its capture limit".into());
    }
    Ok(output)
  }

  async fn run_verifier_process(
    inputs: &TrustedPublicInputs,
    runtime: &TrustedVerifierRuntime,
    manifest_mode: &str,
    verifier_script: &Path,
  ) -> StdResult<VerifierOutput, String> {
    if !matches!(manifest_mode, "--manifest-out" | "--verify-manifest") {
      return Err("unsupported public manifest verifier mode".into());
    }
    if !verifier_script.is_absolute() {
      return Err("trusted public verifier resource path must be absolute".into());
    }
    let verifier_metadata = fs::symlink_metadata(verifier_script)
      .map_err(|error| format!("could not inspect trusted public verifier resource: {error}"))?;
    if verifier_metadata.file_type().is_symlink() || !verifier_metadata.is_file() {
      return Err("trusted public verifier resource must be a regular file".into());
    }
    let git_directory = runtime
      .git_executable
      .parent()
      .ok_or_else(|| "trusted Git executable has no parent directory".to_owned())?;
    let mut command = TokioCommand::new(&runtime.interpreter);
    command
      .env_clear()
      .env("PATH", git_directory)
      .env("HOME", &runtime.home)
      .env("PYTHONDONTWRITEBYTECODE", "1")
      .env("PYTHONNOUSERSITE", "1")
      .current_dir(&inputs.repository)
      .arg(verifier_script)
      .arg(&inputs.repository)
      .arg(&inputs.commit)
      .arg(&inputs.vault_path)
      .arg(&inputs.source_root)
      .arg(&inputs.mirror_root)
      .arg("--prepared-shape")
      .arg(manifest_mode)
      .arg(&inputs.manifest)
      .arg("--timeout-seconds")
      .arg(runtime.timeout.as_secs_f64().to_string())
      .stdin(Stdio::null())
      .stdout(Stdio::piped())
      .stderr(Stdio::piped())
      .kill_on_drop(true);
    command.as_std_mut().process_group(0);
    let mut child = command
      .spawn()
      .map_err(|error| format!("could not start trusted public verifier: {error}"))?;
    let child_pid = child
      .id()
      .ok_or_else(|| "public verifier has no process ID".to_owned())?;
    let stdout = child
      .stdout
      .take()
      .ok_or_else(|| "public verifier stdout is unavailable".to_owned())?;
    let stderr = child
      .stderr
      .take()
      .ok_or_else(|| "public verifier stderr is unavailable".to_owned())?;
    let mut stdout_task = tokio::spawn(capture_verifier_output(stdout));
    let mut stderr_task = tokio::spawn(capture_verifier_output(stderr));
    let deadline = Instant::now() + runtime.timeout;
    let status = match tokio::time::timeout_at(deadline.into(), child.wait()).await {
      Ok(Ok(status)) => status,
      Ok(Err(error)) => {
        terminate_verifier_group(child_pid, &mut child).await;
        stdout_task.abort();
        stderr_task.abort();
        return Err(format!("could not wait for public verifier: {error}"));
      }
      Err(_) => {
        terminate_verifier_group(child_pid, &mut child).await;
        stdout_task.abort();
        stderr_task.abort();
        return Err("public verifier exceeded its process and pipe deadline".into());
      }
    };
    let remaining = deadline.saturating_duration_since(Instant::now());
    let Ok(Ok(Ok(stdout))) = timeout(remaining, &mut stdout_task).await else {
      terminate_verifier_group(child_pid, &mut child).await;
      stdout_task.abort();
      stderr_task.abort();
      return Err("public verifier stdout did not close before its deadline".into());
    };
    let remaining = deadline.saturating_duration_since(Instant::now());
    let Ok(Ok(Ok(stderr))) = timeout(remaining, &mut stderr_task).await else {
      terminate_verifier_group(child_pid, &mut child).await;
      stderr_task.abort();
      return Err("public verifier stderr did not close before its deadline".into());
    };
    Ok(VerifierOutput { status, stdout, stderr })
  }

  async fn capture_verifier_output<R: AsyncRead + Unpin>(mut reader: R) -> StdResult<CapturedVerifierOutput, String> {
    let mut bytes = Vec::new();
    let mut truncated = false;
    let mut buffer = [0u8; 8_192];
    loop {
      let count = reader
        .read(&mut buffer)
        .await
        .map_err(|error| format!("could not read public verifier output: {error}"))?;
      if count == 0 {
        break;
      }
      let remaining = MAX_PUBLIC_VERIFIER_OUTPUT_BYTES.saturating_sub(bytes.len());
      let captured = count.min(remaining);
      bytes.extend_from_slice(&buffer[..captured]);
      truncated |= captured != count;
    }
    Ok(CapturedVerifierOutput { bytes, truncated })
  }

  async fn terminate_verifier_group(pid: u32, child: &mut TokioChild) {
    if let Ok(pid) = i32::try_from(pid)
      && let Some(pid) = rustix::process::Pid::from_raw(pid)
    {
      let _ = rustix::process::kill_process_group(pid, rustix::process::Signal::KILL);
    }
    let _ = child.start_kill();
    let _ = timeout(Duration::from_secs(1), child.wait()).await;
  }

  struct VerifierOutput {
    status: ExitStatus,
    stdout: CapturedVerifierOutput,
    stderr: CapturedVerifierOutput,
  }

  struct VerifiedPublicFixture {
    root: PathBuf,
    inputs: TrustedPublicInputs,
    runtime: TrustedVerifierRuntime,
    public_source: Vec<u8>,
  }

  fn verified_public_fixture() -> VerifiedPublicFixture {
    let root = temp_state_dir();
    let repository = root.join("external repo");
    fs::create_dir_all(&repository).expect("create external Git fixture");
    let git = test_executable("git");
    run_fixture_git(&git, &repository, &["init", "-q"]);
    let vault_path = "vault";
    let public_source_path = repository.join(vault_path).join("public/skills/check-email.md");
    fs::create_dir_all(public_source_path.parent().expect("fixture public skill parent"))
      .expect("create Git public skill directory");
    let public_source = b"---\nid: skill-check-email\ntype: skill\ntitle: Check Email\ncreated: 2025-01-01\nmodified: 2025-01-01\nauthor: manual\nsource_tool: manual\nvisibility: public\nlifecycle: active\nstatus: active\ndescription: Read mail safely.\ntools: []\nagents: []\nsecrets: []\nversion: 1\n---\n\nRead the verified public workflow.\n".to_vec();
    fs::write(&public_source_path, &public_source).expect("write Git public skill");
    let private_path = repository.join(vault_path).join("private/hidden.md");
    fs::create_dir_all(private_path.parent().expect("fixture private parent")).expect("create private path");
    fs::write(private_path, b"private corpus fixture\n").expect("write private Git entry");
    run_fixture_git(&git, &repository, &["add", "."]);
    run_fixture_git(
      &git,
      &repository,
      &[
        "-c",
        "user.name=Public verifier fixture",
        "-c",
        "user.email=fixture@example.invalid",
        "commit",
        "-qm",
        "fixture",
      ],
    );
    let output = Command::new(&git)
      .args([
        "-C",
        repository.to_str().expect("fixture path is UTF-8"),
        "rev-parse",
        "HEAD",
      ])
      .output()
      .expect("read fixture commit");
    assert!(output.status.success(), "fixture Git commit resolves");
    let commit = String::from_utf8(output.stdout)
      .expect("Git commit output is UTF-8")
      .trim()
      .to_owned();

    let state_dir = root.join("state");
    let generation = state_dir.join("source-of-truth-memory.verified");
    let source_root = generation.join("source/library");
    let mirror_root = generation.join("mirror/library");
    let fixture_skill = source_root.join("public/skills/check-email.md");
    let mirror_skill = mirror_root.join("public/skills/check-email.md");
    fs::create_dir_all(fixture_skill.parent().expect("source skill parent")).expect("create source skill");
    fs::create_dir_all(mirror_skill.parent().expect("mirror skill parent")).expect("create mirror skill");
    fs::write(&fixture_skill, &public_source).expect("write pristine source skill");
    fs::write(&mirror_skill, &public_source).expect("write prepared mirror skill");
    fs::create_dir_all(&generation).expect("create public generation");
    fs::write(generation.join("snapshot.commit"), &commit).expect("write generation commit marker");
    let launcher = generation.join("serve-mcp.sh");
    fs::write(&launcher, "#!/bin/sh\nexit 0\n").expect("write generation launcher");
    let manifest = generation.join("public.manifest.json");
    let runtime_home = root.join("runtime-home");
    fs::create_dir_all(&runtime_home).expect("create isolated runtime home");
    let runtime = TrustedVerifierRuntime {
      interpreter: test_executable("python3"),
      resource_root: repository_root(),
      git_executable: git,
      home: runtime_home,
      timeout: Duration::from_secs(10),
    };
    VerifiedPublicFixture {
      root,
      inputs: TrustedPublicInputs {
        repository,
        commit,
        vault_path: vault_path.to_owned(),
        state_dir,
        generation,
        launcher,
        source_root,
        mirror_root,
        manifest,
      },
      runtime,
      public_source,
    }
  }

  fn test_executable(name: &str) -> PathBuf {
    env::split_paths(&env::var_os("PATH").expect("test PATH is set"))
      .map(|directory| directory.join(name))
      .find(|candidate| candidate.is_file())
      .and_then(|candidate| candidate.canonicalize().ok())
      .unwrap_or_else(|| panic!("test executable {name} is available"))
  }

  fn run_fixture_git(git: &Path, repository: &Path, arguments: &[&str]) {
    let output = Command::new(git)
      .arg("-C")
      .arg(repository)
      .args(arguments)
      .output()
      .expect("run explicit Git fixture command");
    assert!(
      output.status.success(),
      "fixture Git command failed: {}",
      String::from_utf8_lossy(&output.stderr)
    );
  }

  async fn generate_fixture_manifest(fixture: &VerifiedPublicFixture) {
    generate_manifest_for(&fixture.inputs, &fixture.runtime).await;
  }

  async fn generate_manifest_for(inputs: &TrustedPublicInputs, runtime: &TrustedVerifierRuntime) {
    let output = run_public_verifier(inputs, runtime, "--manifest-out")
      .await
      .expect("run manifest generator");
    assert!(
      output.status.success(),
      "fixture manifest generation failed: {}{}",
      String::from_utf8_lossy(&output.stderr.bytes),
      String::from_utf8_lossy(&output.stdout.bytes)
    );
  }

  fn refreshed_public_inputs(fixture: &VerifiedPublicFixture) -> (TrustedPublicInputs, Vec<u8>) {
    let old = std::str::from_utf8(&fixture.public_source).expect("fixture skill is UTF-8");
    let new = old.replace(
      "Read the verified public workflow.",
      "Read the refreshed public workflow.",
    );
    let public_source = new.into_bytes();
    let repository_skill = fixture.inputs.repository.join("vault/public/skills/check-email.md");
    fs::write(&repository_skill, &public_source).expect("update Git public skill for refresh");
    run_fixture_git(
      &fixture.runtime.git_executable,
      &fixture.inputs.repository,
      &["add", "."],
    );
    run_fixture_git(
      &fixture.runtime.git_executable,
      &fixture.inputs.repository,
      &[
        "-c",
        "user.name=Public verifier fixture",
        "-c",
        "user.email=fixture@example.invalid",
        "commit",
        "-qm",
        "refresh fixture",
      ],
    );
    let output = Command::new(&fixture.runtime.git_executable)
      .args([
        "-C",
        fixture.inputs.repository.to_str().expect("fixture path is UTF-8"),
        "rev-parse",
        "HEAD",
      ])
      .output()
      .expect("read refreshed Git commit");
    assert!(output.status.success(), "refreshed fixture Git commit resolves");
    let commit = String::from_utf8(output.stdout)
      .expect("refreshed Git output is UTF-8")
      .trim()
      .to_owned();

    let generation = fixture.inputs.state_dir.join("source-of-truth-memory.refreshed");
    let source_root = generation.join("source/library");
    let mirror_root = generation.join("mirror/library");
    let source_skill = source_root.join("public/skills/check-email.md");
    let mirror_skill = mirror_root.join("public/skills/check-email.md");
    fs::create_dir_all(source_skill.parent().expect("refreshed source parent")).expect("create refreshed source");
    fs::create_dir_all(mirror_skill.parent().expect("refreshed mirror parent")).expect("create refreshed mirror");
    fs::write(&source_skill, &public_source).expect("write refreshed source skill");
    fs::write(&mirror_skill, &public_source).expect("write refreshed mirror skill");
    fs::write(generation.join("snapshot.commit"), &commit).expect("write refreshed generation commit");
    let launcher = generation.join("serve-mcp.sh");
    fs::write(&launcher, "#!/bin/sh\nexit 0\n").expect("write refreshed launcher");
    (
      TrustedPublicInputs {
        repository: fixture.inputs.repository.clone(),
        commit,
        vault_path: fixture.inputs.vault_path.clone(),
        state_dir: fixture.inputs.state_dir.clone(),
        generation: generation.clone(),
        launcher,
        source_root,
        mirror_root,
        manifest: generation.join("public.manifest.json"),
      },
      public_source,
    )
  }

  fn synthetic_public_mcp_session(runtime: &TrustedVerifierRuntime, label: &str, calls_path: &Path) -> McpSession {
    let script = r#"import json, pathlib, sys
label, calls_path = sys.argv[1:]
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
        pathlib.Path(calls_path).open("a", encoding="utf-8").write(label + "\n")
        result = {"content":[{"type":"text","text":"PRIVATE MCP BODY " + label}]}
    else:
        result = {}
    print(json.dumps({"jsonrpc":"2.0","id":request_id,"result":result}), flush=True)
"#;
    let mut command = Command::new(&runtime.interpreter);
    command
      .env_clear()
      .arg("-u")
      .arg("-c")
      .arg(script)
      .arg(label)
      .arg(calls_path)
      .current_dir(&runtime.home);
    McpSession::connect_test_command(command).expect("start synthetic generation MCP session")
  }

  async fn serve_public_requests(context: BrokerRequestContext, requests: &[Value]) -> Vec<Value> {
    let (client, server) = tokio::io::duplex(64 * 1024);
    let (server_reader, server_writer) = split(server);
    let server_task = tokio::spawn(serve_mcp_stream(server_reader, server_writer, context, None));
    let (client_reader, mut client_writer) = split(client);
    for request in requests {
      let mut line = serde_json::to_vec(request).expect("encode public stream request");
      line.push(b'\n');
      client_writer
        .write_all(&line)
        .await
        .expect("write public stream request");
    }
    client_writer.shutdown().await.expect("close public request stream");
    let mut output = TokioBufReader::new(client_reader);
    let mut responses = Vec::new();
    let mut line = String::new();
    while output.read_line(&mut line).await.expect("read public stream response") != 0 {
      responses.push(serde_json::from_str::<Value>(&line).expect("public stream response is JSON"));
      line.clear();
    }
    server_task
      .await
      .expect("public stream task joins")
      .expect("public stream completes");
    responses
  }

  impl Drop for VerifiedPublicFixture {
    fn drop(&mut self) {
      let _ = fs::remove_dir_all(&self.root);
    }
  }

  async fn exercise_verified_public_skill_routes(fixture: &VerifiedPublicFixture, verified: &VerifiedPublicGeneration) {
    let (selector, skills_selector, project_map) = selector_resources();
    let selected = verified
      .dispatch(
        json!({
          "jsonrpc":"2.0",
          "id":1,
          "method":"tools/call",
          "params":{"name":"sot_skills_select","arguments":{}}
        }),
        selector.clone(),
        skills_selector.clone(),
        project_map.clone(),
      )
      .await
      .expect("public selection revalidates and returns a response")
      .expect("public selection returns a response");
    assert_eq!(
      selected
        .pointer("/result/structuredContent/skills/0/path")
        .and_then(Value::as_str),
      Some("public/skills/check-email.md")
    );
    let exact = verified
      .dispatch(
        json!({
          "jsonrpc":"2.0",
          "id":2,
          "method":"tools/call",
          "params":{"name":"bm_read","arguments":{
            "identifier":"public/skills/check-email.md",
            "exact_source":true,
            "expected_snapshot_commit":fixture.inputs.commit
          }}
        }),
        selector.clone(),
        skills_selector.clone(),
        project_map.clone(),
      )
      .await
      .expect("public exact read revalidates and returns a response")
      .expect("public exact read returns a response");
    assert_eq!(
      exact.pointer("/result/content/0/text").and_then(Value::as_str),
      Some(std::str::from_utf8(&fixture.public_source).expect("fixture source is UTF-8"))
    );
    assert_eq!(
      exact
        .pointer("/result/structuredContent/snapshot_commit")
        .and_then(Value::as_str),
      Some(fixture.inputs.commit.as_str())
    );
    fs::write(&fixture.inputs.manifest, b"tampered after construction").expect("tamper manifest after public binding");
    let stale = verified
      .dispatch(
        json!({
          "jsonrpc":"2.0",
          "id":3,
          "method":"tools/call",
          "params":{"name":"bm_read","arguments":{
            "identifier":"public/skills/check-email.md",
            "exact_source":true,
            "expected_snapshot_commit":fixture.inputs.commit
          }}
        }),
        selector,
        skills_selector,
        project_map,
      )
      .await
      .expect_err("tampering after construction must fail before dispatch");
    assert!(stale.contains("revalidated"), "unexpected stale binding error: {stale}");
  }

  #[tokio::test]
  async fn verified_public_generation_binds_git_manifest_and_a_dedicated_session() {
    let fixture = verified_public_fixture();
    generate_fixture_manifest(&fixture).await;
    let verified = construct_verified_public_generation(&fixture.inputs, &fixture.runtime)
      .await
      .expect("trusted Git manifest produces a verified public generation");
    assert_eq!(verified.manifest, fixture.inputs.manifest);
    assert!(
      verified.snapshot.launcher_pointer.is_none(),
      "verified generation does not use an owner pointer"
    );
    let snapshot = verified
      .snapshot
      .explicit_snapshot
      .as_ref()
      .expect("verified public generation carries an explicit snapshot");
    assert_eq!(snapshot.commit, fixture.inputs.commit);
    assert_eq!(snapshot.source_root, fixture.inputs.source_root);

    let owner_session = Arc::new(Mutex::new(SessionSlot::empty()));
    assert!(
      !Arc::ptr_eq(&owner_session, &verified.access.session),
      "public construction creates its own session slot"
    );
    exercise_verified_public_skill_routes(&fixture, &verified).await;
    assert!(
      owner_session.lock().expect("owner session lock").session.is_none()
        && verified
          .access
          .session
          .lock()
          .expect("public session lock")
          .session
          .is_none(),
      "public exact operations do not connect through or populate either Basic Memory session"
    );
  }

  #[tokio::test]
  #[allow(clippy::too_many_lines)]
  async fn production_public_only_access_revalidates_and_never_falls_back_or_reconnects() {
    let fixture = verified_public_fixture();
    generate_fixture_manifest(&fixture).await;
    let verified = construct_verified_public_generation(&fixture.inputs, &fixture.runtime)
      .await
      .expect("trusted inputs construct the verified archive");
    verified
      .archive
      .verify_public_entry("skills/check-email.md", &fixture.public_source)
      .await
      .expect("the original served body matches its verified manifest Git blob");
    let source_path = fixture.inputs.source_root.join("public/skills/check-email.md");
    let original = fs::read(&source_path).expect("read source skill bytes");
    let replacement = b"replacement captured during a pathname race\n";
    fs::write(&source_path, replacement).expect("replace source bytes temporarily");
    let captured_during_replacement = fs::read(&source_path).expect("capture replaced source bytes");
    fs::write(&source_path, &original).expect("restore pinned source bytes");
    let Err(error) = verified
      .archive
      .verify_public_entry("skills/check-email.md", &captured_during_replacement)
      .await
    else {
      panic!("bytes captured from a controlled replacement must not match the pinned Git blob");
    };
    assert!(error.to_string().contains("served public entry bytes"));
    let mut wrong_source = verified.snapshot.clone();
    wrong_source
      .explicit_snapshot
      .as_mut()
      .expect("explicit verified snapshot")
      .source_root = fixture.root.join("unverified-source");
    assert!(BrokerAccess::public_only(verified.archive.clone(), wrong_source).is_err());
    let access = BrokerAccess::public_only(verified.archive.clone(), verified.snapshot.clone())
      .expect("production public access requires an explicit matching snapshot");
    let binding = Arc::clone(
      access
        .public_generation
        .as_ref()
        .expect("production generation binding"),
    );
    let binding_guard = binding.lock().await;
    let notification = tokio::time::timeout(
      Duration::from_millis(100),
      dispatch_with_snapshot_context(
        json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
        access.clone(),
        verified.snapshot.clone(),
        None,
        None,
        None,
      ),
    )
    .await
    .expect("no-ID notifications are ignored without waiting for verifier lock");
    assert!(notification.is_none());
    for request in [
      json!({"jsonrpc":"2.0","id":21,"method":"skills/list","params":{}}),
      json!({"jsonrpc":"2.0","id":22,"method":"skills/get","params":{"uri":"skill://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/example/SKILL.md"}}),
      json!({"jsonrpc":"2.0","id":23,"method":"resources/list","params":{}}),
      json!({"jsonrpc":"2.0","id":24,"method":"resources/read","params":{"uri":"skill://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/example/SKILL.md"}}),
      json!({"jsonrpc":"2.0","id":25,"method":"tools/call","params":{"name":"sot_skills_select","arguments":{}}}),
    ] {
      let response = tokio::time::timeout(
        Duration::from_millis(100),
        dispatch_with_snapshot_context(request, access.clone(), verified.snapshot.clone(), None, None, None),
      )
      .await
      .expect("unrouted public selector requests fail before waiting for generation lock")
      .expect("request-specific denial response");
      assert!(response.pointer("/error/message").is_some());
    }
    drop(binding_guard);
    assert!(access
      .authorize_request(
        "tools/call",
        &json!({"params":{"name":"bm_read","arguments":{"identifier":"public/skills/check-email.md","exact_source":true,"expected_snapshot_commit":fixture.inputs.commit}}}),
        None,
      )
      .is_err());
    let owner_slot = Arc::new(Mutex::new(SessionSlot::empty()));
    assert!(!Arc::ptr_eq(&owner_slot, &access.session));

    let (selector, skills_selector, project_map) = selector_resources();
    let list = dispatch_with_snapshot_context(
      json!({"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}),
      access.clone(),
      verified.snapshot.clone(),
      selector.clone(),
      skills_selector.clone(),
      project_map.clone(),
    )
    .await
    .expect("tools/list reply");
    let names = list
      .pointer("/result/tools")
      .and_then(Value::as_array)
      .expect("public tool list")
      .iter()
      .filter_map(|tool| tool.get("name").and_then(Value::as_str))
      .collect::<Vec<_>>();
    assert_eq!(names, ["bm_read"]);
    let initialized = dispatch_with_snapshot_context(
      json!({"jsonrpc":"2.0","id":26,"method":"initialize","params":{}}),
      access.clone(),
      verified.snapshot.clone(),
      selector.clone(),
      skills_selector.clone(),
      project_map.clone(),
    )
    .await
    .expect("PublicOnly initialization response");
    assert!(initialized.pointer("/result/capabilities/tools").is_some());
    assert!(initialized.pointer("/result/capabilities/resources").is_none());
    assert!(
      initialized
        .pointer("/result/capabilities/extensions/io.modelcontextprotocol~1skills")
        .is_none()
    );

    let search = dispatch_with_snapshot_context(
      json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"bm_search","arguments":{"query":"private"}}}),
      access.clone(),
      verified.snapshot.clone(),
      selector.clone(),
      skills_selector.clone(),
      project_map.clone(),
    )
    .await
    .expect("search rejection");
    assert!(search.pointer("/error/message").is_some());
    assert!(access.session.lock().expect("dedicated public slot").session.is_none());
    assert!(owner_slot.lock().expect("owner slot").session.is_none());

    let exact = dispatch_with_snapshot_context(
      json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"bm_read","arguments":{"identifier":"public/skills/check-email.md","exact_source":true,"expected_snapshot_commit":fixture.inputs.commit}}}),
      access.clone(),
      verified.snapshot.clone(),
      selector.clone(),
      skills_selector.clone(),
      project_map.clone(),
    )
    .await
    .expect("public exact read");
    assert_eq!(
      exact.pointer("/result/content/0/text").and_then(Value::as_str),
      Some(std::str::from_utf8(&fixture.public_source).expect("public source is UTF-8"))
    );
    for (id, method) in [(6, "skills/list"), (16, "resources/list")] {
      let listing = dispatch_with_snapshot_context(
        json!({"jsonrpc":"2.0","id":id,"method":method,"params":{}}),
        access.clone(),
        verified.snapshot.clone(),
        selector.clone(),
        skills_selector.clone(),
        project_map.clone(),
      )
      .await
      .expect("unrouted public skill listing response");
      assert!(
        listing
          .pointer("/error/message")
          .and_then(Value::as_str)
          .is_some_and(|message| message.contains("unavailable"))
      );
    }
    let selection = dispatch_with_snapshot_context(
      json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"sot_skills_select","arguments":{}}}),
      access.clone(),
      verified.snapshot.clone(),
      selector.clone(),
      skills_selector.clone(),
      project_map.clone(),
    )
    .await
    .expect("public skill selection");
    assert!(
      selection
        .pointer("/error/message")
        .and_then(Value::as_str)
        .is_some_and(|message| message.contains("selector provenance is bound"))
    );

    let root_uri = format!("skill://{}/check-email/SKILL.md", fixture.inputs.commit);
    let skill_detail = dispatch_with_snapshot_context(
      json!({"jsonrpc":"2.0","id":11,"method":"skills/get","params":{"uri":root_uri}}),
      access.clone(),
      verified.snapshot.clone(),
      selector.clone(),
      skills_selector.clone(),
      project_map.clone(),
    )
    .await
    .expect("public skill detail");
    assert!(
      skill_detail
        .pointer("/error/message")
        .and_then(Value::as_str)
        .is_some_and(|message| message.contains("selector and runtime are bound")),
      "legacy detail should be rejected with its provenance reason: {skill_detail}"
    );
    let resource_uri = format!("skill://{}/check-email/SKILL.md", fixture.inputs.commit);
    let resource = dispatch_with_snapshot_context(
      json!({"jsonrpc":"2.0","id":12,"method":"resources/read","params":{"uri":resource_uri}}),
      access.clone(),
      verified.snapshot.clone(),
      selector.clone(),
      skills_selector.clone(),
      project_map.clone(),
    )
    .await
    .expect("generated legacy resource rejection");
    assert!(
      resource
        .pointer("/error/message")
        .and_then(Value::as_str)
        .is_some_and(|message| message.contains("selector and runtime are bound"))
    );

    let marker = fixture
      .inputs
      .launcher
      .parent()
      .expect("generation directory")
      .join("snapshot.commit");
    let original_marker = fs::read(&marker).expect("read snapshot marker");
    let alternate_marker = if original_marker.starts_with(b"000000") {
      b"ffffffffffffffffffffffffffffffffffffffff\n".to_vec()
    } else {
      b"0000000000000000000000000000000000000000\n".to_vec()
    };
    fs::write(&marker, alternate_marker).expect("change active generation marker");
    for (id, method) in [(8, "ping"), (9, "tools/list")] {
      let stale_marker = dispatch_with_snapshot_context(
        json!({"jsonrpc":"2.0","id":id,"method":method,"params":{}}),
        access.clone(),
        verified.snapshot.clone(),
        selector.clone(),
        skills_selector.clone(),
        project_map.clone(),
      )
      .await
      .expect("snapshot marker failure response");
      assert!(stale_marker.pointer("/error/message").is_some());
    }
    fs::write(&marker, original_marker).expect("restore snapshot marker");

    let pointer_snapshot = SnapshotContext::active_pointer(fixture.inputs.state_dir.join("owner-pointer"));
    let pointer_request = dispatch_with_snapshot_context(
      json!({"jsonrpc":"2.0","id":4,"method":"initialize","params":{}}),
      access.clone(),
      pointer_snapshot,
      selector.clone(),
      skills_selector.clone(),
      project_map.clone(),
    )
    .await
    .expect("pointer mismatch rejection");
    assert!(pointer_request.pointer("/error/message").is_some());

    let (next_inputs, _) = refreshed_public_inputs(&fixture);
    generate_manifest_for(&next_inputs, &fixture.runtime).await;
    let next = construct_verified_public_generation(&next_inputs, &fixture.runtime)
      .await
      .expect("candidate public archive");
    let binding_guard = binding.lock().await;
    let request_started = Arc::new(tokio::sync::Notify::new());
    let request_started_task = Arc::clone(&request_started);
    let in_flight_access = access.clone();
    let in_flight_snapshot = verified.snapshot.clone();
    let in_flight = tokio::spawn(async move {
      request_started_task.notify_one();
      dispatch_with_snapshot_context(
        json!({"jsonrpc":"2.0","id":10,"method":"ping","params":{}}),
        in_flight_access,
        in_flight_snapshot,
        None,
        None,
        None,
      )
      .await
    });
    tokio::time::timeout(Duration::from_secs(2), request_started.notified())
      .await
      .expect("the old-generation request reached the binding lock");
    tokio::task::yield_now().await;
    let refresh_access = access.clone();
    let candidate_archive = next.archive.clone();
    let candidate_snapshot = next.snapshot.clone();
    let refresh = tokio::spawn(async move {
      refresh_access
        .refresh_public_only(candidate_archive, candidate_snapshot)
        .await
    });
    tokio::task::yield_now().await;
    drop(binding_guard);
    let in_flight_response = tokio::time::timeout(Duration::from_secs(5), in_flight)
      .await
      .expect("in-flight request completed before refresh")
      .expect("in-flight dispatch task completed")
      .expect("in-flight ping response");
    assert!(in_flight_response.pointer("/result").is_some());
    let refreshed = tokio::time::timeout(Duration::from_secs(10), refresh)
      .await
      .expect("refresh completed after the in-flight request")
      .expect("refresh task completed")
      .expect("refresh rebinds only the existing public generation");
    assert!(
      refreshed
        .session
        .lock()
        .expect("refreshed public slot")
        .session
        .is_none()
    );
    assert!(
      owner_slot
        .lock()
        .expect("owner slot remains separate")
        .session
        .is_none()
    );
    let stale = dispatch_with_snapshot_context(
      json!({"jsonrpc":"2.0","id":5,"method":"initialize","params":{}}),
      access,
      verified.snapshot,
      selector.clone(),
      skills_selector.clone(),
      project_map.clone(),
    )
    .await
    .expect("stale generation rejection");
    assert!(
      stale
        .pointer("/error/message")
        .and_then(Value::as_str)
        .is_some_and(|message| message.contains("epoch"))
    );
    let new_exact = dispatch_with_snapshot_context(
      json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"bm_read","arguments":{"identifier":"public/skills/check-email.md","exact_source":true,"expected_snapshot_commit":next_inputs.commit}}}),
      refreshed.clone(),
      next.snapshot,
      selector.clone(),
      skills_selector.clone(),
      project_map.clone(),
    )
    .await
    .expect("new generation public exact read");
    assert!(new_exact.pointer("/result/content/0/text").is_some());
    fs::write(&next_inputs.manifest, b"tampered after refresh").expect("tamper with the current public manifest");
    let stale_archive = dispatch_with_snapshot_context(
      json!({"jsonrpc":"2.0","id":8,"method":"initialize","params":{}}),
      refreshed,
      SnapshotContext {
        launcher_pointer: None,
        explicit_snapshot: Some(
          ResolvedSnapshot::from_generation(
            &next_inputs.state_dir,
            &next_inputs.launcher,
            "candidate snapshot remains explicit",
          )
          .expect("candidate snapshot remains available"),
        ),
      },
      selector,
      skills_selector,
      project_map,
    )
    .await
    .expect("revalidation failure response");
    assert!(
      stale_archive
        .pointer("/error/message")
        .and_then(Value::as_str)
        .is_some_and(|message| message.contains("revalidated"))
    );
  }

  #[tokio::test]
  async fn verified_public_generation_rejects_missing_and_tampered_manifests_without_fallback() {
    let fixture = verified_public_fixture();
    generate_fixture_manifest(&fixture).await;
    let original = fs::read(&fixture.inputs.manifest).expect("read generated manifest");
    let nested_repository = fixture.inputs.repository.join("vault");
    let nested_spec = super::super::public_generation::PublicArchiveSpec::explicit(
      nested_repository,
      fixture.inputs.commit.clone(),
      fixture.inputs.vault_path.clone(),
      fixture.inputs.source_root.clone(),
      fixture.inputs.mirror_root.clone(),
      fixture.inputs.manifest.clone(),
    )
    .expect("construct nested Git repository candidate");
    let nested_runtime = super::super::public_generation::PublicVerifierRuntime::explicit(
      fixture.runtime.interpreter.clone(),
      fixture.runtime.resource_root.clone(),
      fixture.runtime.git_executable.clone(),
      fixture.runtime.home.clone(),
      fixture.runtime.timeout,
    )
    .expect("construct explicit verifier runtime");
    let Err(error) = super::super::public_generation::VerifiedPublicArchive::verify(nested_spec, nested_runtime).await
    else {
      panic!("a nested path inside the Git worktree must not be accepted as the worktree root");
    };
    assert!(
      error.to_string().contains("worktree root"),
      "unexpected nested repository failure: {error}"
    );

    let mut tampered = original;
    let byte = tampered
      .iter_mut()
      .rev()
      .find(|byte| **byte != b'\n')
      .expect("manifest has content");
    *byte = if *byte == b'0' { b'1' } else { b'0' };
    fs::write(&fixture.inputs.manifest, tampered).expect("tamper generated manifest");
    let owner_session = Arc::new(Mutex::new(SessionSlot::empty()));
    let Err(error) = construct_verified_public_generation(&fixture.inputs, &fixture.runtime).await else {
      panic!("tampered manifest must prevent public construction");
    };
    assert!(error.contains("manifest"), "unexpected manifest failure: {error}");
    assert!(owner_session.lock().expect("owner session lock").session.is_none());

    let mut mismatched_mirror = fixture.inputs.clone();
    mismatched_mirror.mirror_root = fixture.inputs.source_root.clone();
    let Err(error) = construct_verified_public_generation(&mismatched_mirror, &fixture.runtime).await else {
      panic!("mirror outside the named generation must prevent public construction");
    };
    assert!(error.contains("one explicit generation"));
    let mut mismatched_manifest = fixture.inputs.clone();
    mismatched_manifest.manifest = fixture.inputs.launcher.clone();
    let Err(error) = construct_verified_public_generation(&mismatched_manifest, &fixture.runtime).await else {
      panic!("manifest outside the named generation must prevent public construction");
    };
    assert!(error.contains("one explicit generation"));

    fs::write(&fixture.inputs.manifest, b"{}").expect("restore non-authoritative manifest placeholder");
    fs::remove_file(&fixture.inputs.manifest).expect("remove manifest");
    let Err(error) = construct_verified_public_generation(&fixture.inputs, &fixture.runtime).await else {
      panic!("missing manifest must prevent public construction");
    };
    assert!(
      error.contains("manifest"),
      "unexpected missing-manifest failure: {error}"
    );
    assert!(owner_session.lock().expect("owner session lock").session.is_none());
  }

  #[tokio::test]
  async fn verified_public_generation_timeout_kills_verifier_descendants_holding_pipes() {
    let mut fixture = verified_public_fixture();
    generate_fixture_manifest(&fixture).await;
    let slow_verifier = fixture.root.join("slow-verifier.py");
    let marker = slow_verifier.with_extension("marker");
    fs::write(
      &slow_verifier,
      "import pathlib, subprocess, sys, time\n".to_owned()
        + "marker = pathlib.Path(__file__).with_suffix('.marker')\n"
        + "code = \"import pathlib,sys,time;time.sleep(0.7);pathlib.Path(sys.argv[1]).write_text('late')\"\n"
        + "subprocess.Popen([sys.executable, '-c', code, str(marker)])\n",
    )
    .expect("write trusted timeout verifier fixture");
    fixture.runtime.timeout = Duration::from_millis(200);
    let started = Instant::now();
    let Err(error) = run_verifier_process(&fixture.inputs, &fixture.runtime, "--verify-manifest", &slow_verifier).await
    else {
      panic!("hanging verifier runner must time out");
    };
    assert!(error.contains("deadline"), "unexpected timeout failure: {error}");
    assert!(
      started.elapsed() < Duration::from_secs(3),
      "verifier timeout exceeded its process bound"
    );
    tokio::time::sleep(Duration::from_secs(1)).await;
    assert!(
      !marker.exists(),
      "same-group verifier descendant must be killed before it can write"
    );
  }

  #[tokio::test]
  #[allow(clippy::too_many_lines)]
  async fn verified_public_scope_persists_across_stream_reconnect_and_refresh() {
    let fixture = verified_public_fixture();
    generate_fixture_manifest(&fixture).await;
    let verified = construct_verified_public_generation(&fixture.inputs, &fixture.runtime)
      .await
      .expect("trusted Git manifest produces generation A");
    let pointer = fixture.inputs.state_dir.join("current-launcher");
    fs::write(&pointer, fixture.inputs.launcher.as_os_str().as_encoded_bytes()).expect("publish generation A");
    let generation_a = verified.at_active_pointer(pointer.clone());
    let public_session = Arc::clone(&generation_a.access.session);
    let owner_session = Arc::new(Mutex::new(SessionSlot::bound(
      &fixture.inputs.launcher,
      &fixture.inputs.commit,
      Some(synthetic_public_mcp_session(
        &fixture.runtime,
        "owner",
        &fixture.root.join("owner-mcp-calls.log"),
      )),
    )));
    *public_session.lock().expect("public session lock") = SessionSlot::bound(
      &fixture.inputs.launcher,
      &fixture.inputs.commit,
      Some(synthetic_public_mcp_session(
        &fixture.runtime,
        "public-a",
        &fixture.root.join("public-a-mcp-calls.log"),
      )),
    );
    let service = super::super::service::VaultService::test_with_public_session(
      fixture.root.clone(),
      fixture.inputs.state_dir.clone(),
      fixture.inputs.launcher.clone(),
      fixture.inputs.commit.clone(),
      Arc::clone(&public_session),
    );

    let skill_uri = format!("skill://{}/check-email/SKILL.md", fixture.inputs.commit);
    let requests = [
      json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{}}),
      json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
      json!({"jsonrpc":"2.0","id":2,"method":"skills/list","params":{}}),
      json!({"jsonrpc":"2.0","id":3,"method":"skills/get","params":{"uri":skill_uri}}),
      json!({"jsonrpc":"2.0","id":4,"method":"resources/list","params":{}}),
      json!({"jsonrpc":"2.0","id":5,"method":"resources/read","params":{"uri":skill_uri}}),
      json!({"jsonrpc":"2.0","id":6,"method":"tools/list","params":{}}),
      json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"sot_rules_select","arguments":{"project":"source-of-truth"}}}),
      json!({"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"bm_search","arguments":{"query":"private","scope":"owner"},"scope":"owner"}}),
      json!({"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"bm_read","arguments":{"identifier":"private/hidden.md"}}}),
      json!({"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"bm_read","arguments":{"identifier":"public/skills/check-email.md","exact_source":true,"expected_snapshot_commit":fixture.inputs.commit}}}),
      json!({"jsonrpc":"2.0","id":11,"method":"tools/call","params":{"name":"sot_skills_select","arguments":{}}}),
    ];
    let (selector, skills_selector, project_map) = selector_resources();
    let responses = serve_public_requests(
      generation_a.request_context(selector, skills_selector, project_map),
      &requests,
    )
    .await;
    assert_eq!(responses.len(), 11, "notifications do not receive replies");
    assert_eq!(
      responses[1]
        .pointer("/result/skills/0/frontmatter/name")
        .and_then(Value::as_str),
      Some("check-email")
    );
    assert!(
      responses[4]
        .pointer("/result/contents/0/text")
        .and_then(Value::as_str)
        .is_some_and(|text| text.contains("Read the verified public workflow."))
    );
    let public_tools: Vec<&str> = responses[5]
      .pointer("/result/tools")
      .and_then(Value::as_array)
      .expect("verified public tool list")
      .iter()
      .filter_map(|tool| tool.get("name").and_then(Value::as_str))
      .collect();
    assert_eq!(public_tools, ["bm_read", "sot_skills_select"]);
    for response in &responses[6..9] {
      assert!(response.pointer("/error/message").and_then(Value::as_str).is_some());
    }
    assert_eq!(
      responses[9].pointer("/result/content/0/text").and_then(Value::as_str),
      Some(std::str::from_utf8(&fixture.public_source).expect("verified source is UTF-8"))
    );
    assert_eq!(
      responses[10]
        .pointer("/result/structuredContent/skills/0/path")
        .and_then(Value::as_str),
      Some("public/skills/check-email.md")
    );
    assert!(!fixture.root.join("public-a-mcp-calls.log").exists());
    assert!(!fixture.root.join("owner-mcp-calls.log").exists());

    let (selector, skills_selector, project_map) = selector_resources();
    let reconnected = serve_public_requests(
      generation_a.request_context(selector, skills_selector, project_map),
      &[json!({"jsonrpc":"2.0","id":11,"method":"skills/list","params":{}})],
    )
    .await;
    assert_eq!(
      reconnected[0]
        .pointer("/result/skills/0/frontmatter/name")
        .and_then(Value::as_str),
      Some("check-email"),
      "a new stream retains the same verified scope and generation binding"
    );

    let pause = Arc::new(PublicDispatchPause {
      entered: tokio::sync::Notify::new(),
      release: tokio::sync::Notify::new(),
    });
    let refresh_waiting = Arc::new(tokio::sync::Notify::new());
    let mut paused_generation_a = generation_a.clone();
    paused_generation_a.dispatch_pause = Some(Arc::clone(&pause));
    paused_generation_a.refresh_waiting = Some(Arc::clone(&refresh_waiting));
    let (selector, skills_selector, project_map) = selector_resources();
    let in_flight_context = paused_generation_a.request_context(selector, skills_selector, project_map);
    let in_flight_request_value = json!({
      "jsonrpc":"2.0",
      "id":12,
      "method":"resources/read",
      "params":{"uri":format!("skill://{}/check-email/SKILL.md", fixture.inputs.commit)}
    });
    let in_flight_request =
      tokio::spawn(async move { serve_public_requests(in_flight_context, &[in_flight_request_value]).await });
    tokio::time::timeout(Duration::from_secs(10), pause.entered.notified())
      .await
      .expect("the in-flight request reaches the generation guard");

    let (next_inputs, next_source) = refreshed_public_inputs(&fixture);
    generate_manifest_for(&next_inputs, &fixture.runtime).await;
    let next = construct_verified_public_generation(&next_inputs, &fixture.runtime)
      .await
      .expect("trusted Git manifest produces generation B");
    let assert_generation_a_unchanged = || {
      assert_eq!(
        fs::read(&pointer).expect("read active pointer after rejected refresh"),
        fixture.inputs.launcher.as_os_str().as_encoded_bytes(),
        "a rejected refresh must leave the active pointer on generation A"
      );
      let active = public_session
        .lock()
        .expect("lock public session after rejected refresh");
      assert_eq!(
        active.identity,
        Some(super::super::mcp::SessionIdentity::new(
          &fixture.inputs.launcher,
          &fixture.inputs.commit,
        )),
        "a rejected refresh must leave the dedicated session on generation A"
      );
      assert!(active.session.is_some());
      drop(active);
    };
    let wrong_launcher = next_inputs.launcher.with_file_name("other-generation-serve-mcp.sh");
    let Err(error) = generation_a
      .refresh_after_install(
        next.clone(),
        &service,
        wrong_launcher,
        next_inputs.commit.clone(),
        synthetic_public_mcp_session(
          &fixture.runtime,
          "public-wrong-launcher",
          &fixture.root.join("public-wrong-launcher-mcp-calls.log"),
        ),
        Arc::clone(&public_session),
      )
      .await
    else {
      panic!("refresh must reject a launcher outside the verified candidate");
    };
    assert!(error.contains("do not match the verified candidate"));
    assert_generation_a_unchanged();

    let wrong_commit = "0".repeat(40);
    assert_ne!(wrong_commit, next_inputs.commit);
    let Err(error) = generation_a
      .refresh_after_install(
        next.clone(),
        &service,
        next_inputs.launcher.clone(),
        wrong_commit,
        synthetic_public_mcp_session(
          &fixture.runtime,
          "public-wrong-commit",
          &fixture.root.join("public-wrong-commit-mcp-calls.log"),
        ),
        Arc::clone(&public_session),
      )
      .await
    else {
      panic!("refresh must reject a commit outside the verified candidate");
    };
    assert!(error.contains("do not match the verified candidate"));
    assert_generation_a_unchanged();

    let Err(error) = generation_a
      .refresh_after_install(
        next.clone(),
        &service,
        next_inputs.launcher.clone(),
        next_inputs.commit.clone(),
        synthetic_public_mcp_session(
          &fixture.runtime,
          "public-wrong-slot",
          &fixture.root.join("public-wrong-slot-mcp-calls.log"),
        ),
        Arc::clone(&owner_session),
      )
      .await
    else {
      panic!("refresh must not replace the public session with the owner session");
    };
    assert!(error.contains("dedicated session slot"));

    let mut refresh_task = tokio::spawn({
      let generation_a = paused_generation_a.clone();
      let service = service.clone();
      let next = next.clone();
      let runtime = fixture.runtime.clone();
      let log = fixture.root.join("public-b-mcp-calls.log");
      let launcher = next_inputs.launcher.clone();
      let commit = next_inputs.commit.clone();
      let public_session = Arc::clone(&public_session);
      async move {
        generation_a
          .refresh_after_install(
            next,
            &service,
            launcher,
            commit,
            synthetic_public_mcp_session(&runtime, "public-b", &log),
            public_session,
          )
          .await
      }
    });
    tokio::select! {
      () = refresh_waiting.notified() => {},
      result = &mut refresh_task => match result {
        Ok(Err(error)) => panic!("refresh failed before reaching the shared generation guard: {error}"),
        Ok(Ok(_)) => panic!("refresh completed before reaching the shared generation guard"),
        Err(error) => panic!("refresh task failed before reaching the shared generation guard: {error}"),
      },
    }
    tokio::task::yield_now().await;
    assert!(
      !refresh_task.is_finished(),
      "refresh waits for the in-flight public dispatch"
    );
    pause.release.notify_one();
    let in_flight_response = in_flight_request.await.expect("in-flight stream task completes");
    assert!(
      in_flight_response[0]
        .pointer("/result/contents/0/text")
        .and_then(Value::as_str)
        .is_some_and(|text| text.contains("Read the verified public workflow.")),
      "the dispatch which acquired the generation guard before refresh serves generation A"
    );
    let generation_b = refresh_task
      .await
      .expect("refresh task completes")
      .expect("refresh advances only the existing public session binding");

    let (selector, skills_selector, project_map) = selector_resources();
    let stale_a = serve_public_requests(
      generation_a.request_context(selector, skills_selector, project_map),
      &[json!({"jsonrpc":"2.0","id":13,"method":"skills/list","params":{}})],
    )
    .await;
    assert!(
      stale_a[0]
        .pointer("/error/message")
        .and_then(Value::as_str)
        .is_some_and(|message| message.contains("epoch")),
      "refresh epoch invalidates the old context explicitly"
    );

    let (selector, skills_selector, project_map) = selector_resources();
    let refreshed_uri = format!("skill://{}/check-email/SKILL.md", next_inputs.commit);
    let refreshed_responses = serve_public_requests(
      generation_b.request_context(selector, skills_selector, project_map),
      &[
        json!({"jsonrpc":"2.0","id":13,"method":"tools/call","params":{"name":"sot_skills_select","arguments":{}}}),
        json!({"jsonrpc":"2.0","id":14,"method":"resources/read","params":{"uri":refreshed_uri}}),
        json!({"jsonrpc":"2.0","id":15,"method":"tools/call","params":{"name":"bm_read","arguments":{"identifier":"public/skills/check-email.md","exact_source":true,"expected_snapshot_commit":next_inputs.commit}}}),
      ],
    )
    .await;
    assert_eq!(
      refreshed_responses[0]
        .pointer("/result/structuredContent/snapshot_commit")
        .and_then(Value::as_str),
      Some(next_inputs.commit.as_str())
    );
    assert!(
      refreshed_responses[1]
        .pointer("/result/contents/0/text")
        .and_then(Value::as_str)
        .is_some_and(|text| text.contains("Read the refreshed public workflow."))
    );
    assert_eq!(
      refreshed_responses[2]
        .pointer("/result/content/0/text")
        .and_then(Value::as_str),
      Some(std::str::from_utf8(&next_source).expect("refreshed source is UTF-8"))
    );
    assert!(!fixture.root.join("public-b-mcp-calls.log").exists());
    assert!(!fixture.root.join("owner-mcp-calls.log").exists());
    let (selector, skills_selector, project_map) = selector_resources();
    let refreshed_reconnect = serve_public_requests(
      generation_b.request_context(selector, skills_selector, project_map),
      &[json!({"jsonrpc":"2.0","id":16,"method":"tools/call","params":{"name":"sot_skills_select","arguments":{}}})],
    )
    .await;
    assert_eq!(
      refreshed_reconnect[0]
        .pointer("/result/structuredContent/snapshot_commit")
        .and_then(Value::as_str),
      Some(next_inputs.commit.as_str()),
      "reconnection after refresh remains on generation B"
    );
    let owner = owner_session.lock().expect("owner slot after refresh");
    assert_eq!(
      owner.identity,
      Some(super::super::mcp::SessionIdentity::new(
        &fixture.inputs.launcher,
        &fixture.inputs.commit,
      )),
      "refresh leaves the owner session outside the public scope"
    );
    assert!(owner.session.is_some());
    drop(owner);
  }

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
    assert!(result.is_err_and(|message| message.contains("select again")));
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
  fn exact_source_rejects_memory_and_non_public_skill_paths() {
    let (state_dir, launcher, _) = temp_snapshot();
    let result = read_exact_source(
      &state_dir,
      &launcher,
      &json!({"identifier":"public/memory/example.md","exact_source":true}),
    );
    assert!(result.is_err());
    let private_skill = read_exact_source(
      &state_dir,
      &launcher,
      &json!({"identifier":"private/skills/example.md","exact_source":true}),
    );
    assert!(private_skill.is_err());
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
    let session = Arc::new(Mutex::new(SessionSlot::empty()));

    let exact = dispatch_tool_call(
      Value::from(1),
      "bm_read",
      json!({"identifier":"public/rules/example.md","exact_source":true}),
      Arc::clone(&session),
      pointer.clone(),
    )
    .await;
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

    let standard = dispatch_tool_call(
      Value::from(2),
      "bm_read",
      json!({"identifier":"public/rules/example.md","exact_source":false}),
      Arc::clone(&session),
      pointer.clone(),
    )
    .await;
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

    let mismatch = dispatch_tool_call(
      Value::from(3),
      "bm_read",
      json!({"identifier":"public/rules/example.md","exact_source":true,"expected_snapshot_commit":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"}),
      Arc::clone(&session),
      pointer.clone(),
    )
    .await;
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
  async fn request_does_not_use_a_session_from_another_snapshot_generation() {
    let state_dir = temp_state_dir();
    let launcher_a = synthetic_session_generation(&state_dir, "generation-a", 'a', "generation-a", None);
    let launcher_b = synthetic_session_generation(&state_dir, "generation-b", 'b', "generation-b", None);
    let pointer = state_dir.join("current-launcher");
    fs::write(&pointer, launcher_b.as_os_str().as_encoded_bytes()).expect("select generation B");
    let session_a = McpSession::connect(&launcher_a).expect("connect synthetic generation A");
    let session = Arc::new(Mutex::new(SessionSlot::bound(
      &launcher_a,
      &"a".repeat(40),
      Some(session_a),
    )));

    let response = dispatch_tool_call(
      Value::from(1),
      "bm_search",
      json!({"query":"synthetic canary"}),
      session,
      pointer,
    )
    .await;
    let result_marker = response.pointer("/result/content/0/text").and_then(Value::as_str);
    let error = response
      .pointer("/error/message")
      .and_then(Value::as_str)
      .unwrap_or_default();
    let selected = result_marker == Some("generation-b") || error.contains("stale");
    let response_text = response.to_string();
    fs::remove_dir_all(state_dir).expect("remove isolated generation fixtures");
    assert!(
      selected,
      "request must use its selected generation or fail stale, got {response_text}"
    );
  }

  #[tokio::test]
  async fn request_rejects_a_session_without_a_verified_generation_identity() {
    let state_dir = temp_state_dir();
    let launcher_a = synthetic_session_generation(&state_dir, "generation-a", 'a', "generation-a", None);
    let launcher_b = synthetic_session_generation(&state_dir, "generation-b", 'b', "generation-b", None);
    let pointer = state_dir.join("current-launcher");
    fs::write(&pointer, launcher_b.as_os_str().as_encoded_bytes()).expect("select generation B");
    let session_a = McpSession::connect(&launcher_a).expect("connect synthetic generation A");
    let session = Arc::new(Mutex::new(SessionSlot {
      identity: None,
      session: Some(session_a),
    }));

    let response = dispatch_tool_call(
      Value::from(1),
      "bm_search",
      json!({"query":"synthetic canary"}),
      session,
      pointer,
    )
    .await;
    let error = response
      .pointer("/error/message")
      .and_then(Value::as_str)
      .unwrap_or_default();
    let response_text = response.to_string();
    fs::remove_dir_all(state_dir).expect("remove isolated generation fixtures");
    assert!(
      error.contains("stale snapshot"),
      "an unbound session must fail closed, got {response_text}"
    );
  }

  #[tokio::test]
  async fn reconnect_does_not_retarget_a_request_after_the_pointer_switches() {
    let state_dir = temp_state_dir();
    let launcher_b = synthetic_session_generation(&state_dir, "generation-b", 'b', "generation-b", None);
    let pointer = state_dir.join("current-launcher");
    let switched_marker = state_dir.join("generation-a-switched-pointer");
    let launcher_a = synthetic_session_generation(
      &state_dir,
      "generation-a",
      'a',
      "generation-a",
      Some((&pointer, &launcher_b, &switched_marker, None)),
    );
    fs::write(&pointer, launcher_a.as_os_str().as_encoded_bytes()).expect("select generation A");
    let session_a = McpSession::connect(&launcher_a).expect("connect synthetic generation A");
    let session = Arc::new(Mutex::new(SessionSlot::bound(
      &launcher_a,
      &"a".repeat(40),
      Some(session_a),
    )));

    let response = dispatch_tool_call(
      Value::from(1),
      "bm_search",
      json!({"query":"synthetic canary"}),
      session,
      pointer.clone(),
    )
    .await;
    let result_marker = response.pointer("/result/content/0/text").and_then(Value::as_str);
    let error = response
      .pointer("/error/message")
      .and_then(Value::as_str)
      .unwrap_or_default();
    let retained = result_marker == Some("generation-a") || error.contains("stale");
    let switched = switched_marker.exists();
    let pointer_target = fs::read_to_string(&pointer).expect("read switched active pointer");
    let response_text = response.to_string();
    fs::remove_dir_all(state_dir).expect("remove isolated generation fixtures");
    assert!(switched, "generation A must trigger the synthetic pointer switch");
    assert_eq!(
      PathBuf::from(pointer_target),
      launcher_b,
      "fixture switches to generation B"
    );
    assert!(
      retained,
      "request reconnect must stay on generation A or fail stale, got {response_text}"
    );
  }

  #[tokio::test]
  async fn reconnect_fails_stale_when_the_pinned_snapshot_marker_changes() {
    let state_dir = temp_state_dir();
    let launcher_b = synthetic_session_generation(&state_dir, "generation-b", 'b', "generation-b", None);
    let pointer = state_dir.join("current-launcher");
    let switched_marker = state_dir.join("generation-a-invalidated-pointer");
    let commit_marker = state_dir.join("source-of-truth-memory.generation-a/snapshot.commit");
    let launcher_a = synthetic_session_generation(
      &state_dir,
      "generation-a",
      'a',
      "generation-a",
      Some((&pointer, &launcher_b, &switched_marker, Some(&commit_marker))),
    );
    fs::write(&pointer, launcher_a.as_os_str().as_encoded_bytes()).expect("select generation A");
    let session_a = McpSession::connect(&launcher_a).expect("connect synthetic generation A");
    let session = Arc::new(Mutex::new(SessionSlot::bound(
      &launcher_a,
      &"a".repeat(40),
      Some(session_a),
    )));

    let response = dispatch_tool_call(
      Value::from(1),
      "bm_search",
      json!({"query":"synthetic canary"}),
      session,
      pointer,
    )
    .await;
    let error = response
      .pointer("/error/message")
      .and_then(Value::as_str)
      .unwrap_or_default();
    let response_text = response.to_string();
    let invalidated = switched_marker.exists();
    fs::remove_dir_all(state_dir).expect("remove isolated generation fixtures");
    assert!(invalidated, "generation A invalidates its marker before disconnecting");
    assert!(
      error.contains("stale snapshot"),
      "reconnect must fail closed after the pinned marker changes, got {response_text}"
    );
  }

  fn synthetic_session_generation(
    state_dir: &Path,
    generation: &str,
    commit_char: char,
    marker: &str,
    switch_on_first_tool_call: Option<(&Path, &Path, &Path, Option<&Path>)>,
  ) -> PathBuf {
    let directory = state_dir.join(format!("source-of-truth-memory.{generation}"));
    fs::create_dir_all(directory.join("source/library")).expect("create synthetic generation");
    fs::write(
      directory.join("snapshot.commit"),
      format!("{}\n", commit_char.to_string().repeat(40)),
    )
    .expect("write synthetic snapshot marker");
    let marker = serde_json::to_string(marker).expect("encode synthetic marker");
    let (switch_pointer, switch_launcher, switch_marker, change_commit) = switch_on_first_tool_call.map_or_else(
      || {
        (
          "None".to_owned(),
          "None".to_owned(),
          "None".to_owned(),
          "None".to_owned(),
        )
      },
      |(pointer, next_launcher, marker, commit_path)| {
        (
          serde_json::to_string(pointer.to_string_lossy().as_ref()).expect("encode pointer path"),
          serde_json::to_string(next_launcher.to_string_lossy().as_ref()).expect("encode launcher path"),
          serde_json::to_string(marker.to_string_lossy().as_ref()).expect("encode switch marker path"),
          commit_path.map_or_else(
            || "None".to_owned(),
            |path| serde_json::to_string(path.to_string_lossy().as_ref()).expect("encode commit path"),
          ),
        )
      },
    );
    let launcher = directory.join("serve-mcp.sh");
    let source = r"#!/usr/bin/env python3
import json, os, sys
marker = __MARKER__
switch_pointer = __SWITCH_POINTER__
switch_launcher = __SWITCH_LAUNCHER__
switch_marker = __SWITCH_MARKER__
change_commit = __CHANGE_COMMIT__
for line in sys.stdin:
    request = json.loads(line)
    request_id = request.get('id')
    if request_id is None:
        continue
    method = request.get('method')
    if method == 'initialize':
        result = {'protocolVersion':'2024-11-05'}
    elif method == 'tools/list':
        result = {'tools':[{'name':'bm_search'},{'name':'bm_read'}]}
    elif method == 'tools/call':
        if switch_pointer and not os.path.exists(switch_marker):
            temporary = switch_pointer + '.regression-tmp'
            with open(temporary, 'w', encoding='utf-8') as pointer_file:
                pointer_file.write(switch_launcher)
            os.replace(temporary, switch_pointer)
            with open(switch_marker, 'w', encoding='utf-8'):
                pass
            if change_commit:
                with open(change_commit, 'w', encoding='utf-8') as commit_file:
                    commit_file.write('f' * 40 + '\n')
            sys.exit(0)
        result = {'content':[{'type':'text','text':marker}]}
    else:
        result = {}
    print(json.dumps({'jsonrpc':'2.0','id':request_id,'result':result}), flush=True)
"
    .replace("__MARKER__", &marker)
    .replace("__SWITCH_POINTER__", &switch_pointer)
    .replace("__SWITCH_LAUNCHER__", &switch_launcher)
    .replace("__SWITCH_MARKER__", &switch_marker)
    .replace("__CHANGE_COMMIT__", &change_commit);
    fs::write(&launcher, source).expect("write synthetic MCP launcher");
    set_permissions(&launcher, Permissions::from_mode(0o700)).expect("make synthetic launcher executable");
    launcher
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
    let (selector, skills_selector, project_map) = selector_resources();
    let session = Arc::new(Mutex::new(SessionSlot::empty()));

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
      skills_selector.clone(),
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
      skills_selector.clone(),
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
      skills_selector.clone(),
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
      skills_selector.clone(),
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
  async fn public_skill_selection_returns_public_summaries_only() {
    let (state_dir, pointer, _) = public_skill_snapshot();
    let session = Arc::new(Mutex::new(SessionSlot::empty()));

    let selected = dispatch_tool_call(
      Value::from(1),
      "sot_skills_select",
      json!({}),
      Arc::clone(&session),
      pointer.clone(),
    )
    .await;
    assert_eq!(
      selected
        .pointer("/result/structuredContent/skills/0/id")
        .and_then(Value::as_str),
      Some("skill-check-email")
    );
    assert_eq!(
      selected
        .pointer("/result/structuredContent/skills/0/path")
        .and_then(Value::as_str),
      Some("public/skills/check-email.md")
    );
    assert_eq!(
      selected
        .pointer("/result/structuredContent/snapshot_commit")
        .and_then(Value::as_str),
      Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
    );
    let serialized_selection = serde_json::to_string(&selected).expect("serialize skill selection");
    assert!(!serialized_selection.contains("Private body must not appear"));
    assert!(!serialized_selection.contains("skill-hidden"));
    assert!(!serialized_selection.contains("companion"));

    let filtered = dispatch_tool_call(
      Value::from(2),
      "sot_skills_select",
      json!({"id":"skill-check-email"}),
      Arc::clone(&session),
      pointer.clone(),
    )
    .await;
    assert_eq!(filtered.get("result"), selected.get("result"));
    let absent = dispatch_tool_call(
      Value::from(3),
      "sot_skills_select",
      json!({"id":"skill-hidden"}),
      Arc::clone(&session),
      pointer.clone(),
    )
    .await;
    assert_eq!(
      absent
        .pointer("/result/structuredContent/skills")
        .and_then(Value::as_array)
        .map(Vec::len),
      Some(0)
    );
    assert_eq!(
      absent
        .pointer("/result/structuredContent/snapshot_commit")
        .and_then(Value::as_str),
      Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
    );

    let (selector, skills_selector, project_map) = selector_resources();
    let omitted = dispatch(
      json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"sot_skills_select"}}),
      Arc::clone(&session),
      pointer.clone(),
      selector,
      skills_selector,
      project_map,
    )
    .await
    .expect("tool request returns a response");
    assert_eq!(omitted.get("result"), selected.get("result"));
    fs::remove_dir_all(state_dir).expect("remove isolated snapshot fixture");
  }

  const TEST_BUNDLE_URI: &str = "skill://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/sample-bundle/SKILL.md";

  struct BrokerWireClient {
    child: TokioChild,
    input: TokioChildStdin,
    output: TokioBufReader<TokioChildStdout>,
  }

  impl BrokerWireClient {
    fn start(launcher: &Path) -> Self {
      let mut child = TokioCommand::new(launcher)
        .env_clear()
        .env("PATH", env::var_os("PATH").expect("test PATH is set"))
        .env("SOT_MCP_CONNECT_TIMEOUT", "5")
        .kill_on_drop(true)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .expect("generated stdio launcher starts");
      let input = child.stdin.take().expect("launcher stdin is piped");
      let output = TokioBufReader::new(child.stdout.take().expect("launcher stdout is piped"));
      Self { child, input, output }
    }

    async fn request(&mut self, id: u64, method: &str, params: Value) -> Value {
      let request = json!({
        "jsonrpc":"2.0",
        "id":id,
        "method":method,
        "params":params
      });
      self.send(request).await;

      let mut response = String::new();
      timeout(Duration::from_secs(10), self.output.read_line(&mut response))
        .await
        .expect("wire response arrives before timeout")
        .expect("read wire response");
      serde_json::from_str(&response).expect("wire response is JSON")
    }

    async fn notification(&mut self, method: &str, params: Value) {
      self
        .send(json!({"jsonrpc":"2.0","method":method,"params":params}))
        .await;
    }

    async fn send(&mut self, request: Value) {
      let mut request = serde_json::to_vec(&request).expect("encode wire request");
      request.push(b'\n');
      self.input.write_all(&request).await.expect("write wire request");
    }

    async fn stop(&mut self) {
      let _ = self.input.shutdown().await;
      let _ = timeout(Duration::from_secs(2), self.child.kill()).await;
      let _ = timeout(Duration::from_secs(2), self.child.wait()).await;
    }
  }

  struct BrokerStateCleanup(PathBuf);

  impl Drop for BrokerStateCleanup {
    fn drop(&mut self) {
      let _ = fs::remove_dir_all(&self.0);
    }
  }

  impl Drop for BrokerWireClient {
    fn drop(&mut self) {
      let _ = self.child.start_kill();
    }
  }

  fn wire_digest(bytes: &[u8]) -> String {
    let mut digest = String::with_capacity(71);
    digest.push_str("sha256:");
    for byte in Sha256::digest(bytes) {
      write!(digest, "{byte:02x}").expect("writing to a string cannot fail");
    }
    digest
  }

  fn bundle_skill_snapshot() -> (PathBuf, PathBuf) {
    let (state_dir, pointer, _) = public_skill_snapshot();
    let source_root = state_dir.join("source-of-truth-memory.fixture/source/library");
    let bundle = source_root.join("public/skills/sample-bundle");
    fs::create_dir_all(bundle.join("references")).expect("create bundle references");
    fs::create_dir_all(bundle.join("assets")).expect("create bundle assets");
    let sot = json!({
      "id":"skill-sample-bundle","type":"skill","title":"Sample bundle","created":"2026-01-01","modified":"2026-01-01",
      "author":"manual","source_tool":"manual","visibility":"public","lifecycle":"active","tags":[],"version":1,
      "status":"active","tools":[],"agents":[],"secrets":[]
    });
    let sot_string = serde_json::to_string(&sot).expect("encode bundle metadata");
    let sot_yaml = serde_json::to_string(&sot_string).expect("quote bundle metadata");
    let skill_source = format!(
      "---\nname: sample-bundle\ndescription: Synthetic bundle for broker delivery.\nmetadata:\n  sot: {sot_yaml}\n---\n\nRead the reference.\n"
    );
    fs::write(bundle.join("SKILL.md"), skill_source).expect("write bundle skill");
    fs::write(bundle.join("references/guide.md"), b"A synthetic reference.\n").expect("write sidecar");
    fs::write(bundle.join("assets/data.bin"), [0_u8, 255, 17]).expect("write binary asset");
    (state_dir, pointer)
  }

  async fn skill_protocol_call(
    id: u64,
    method: &str,
    params: Value,
    pointer: &Path,
    session: &Arc<Mutex<SessionSlot>>,
  ) -> Value {
    let (selector, skills_selector, project_map) = selector_resources();
    dispatch(
      json!({"jsonrpc":"2.0","id":id,"method":method,"params":params}),
      Arc::clone(session),
      pointer.to_path_buf(),
      selector,
      skills_selector,
      project_map,
    )
    .await
    .expect("skill protocol request returns a response")
  }

  fn assert_legacy_sot(entry: &Value) {
    let legacy_sot = entry
      .pointer("/frontmatter/metadata/sot")
      .and_then(Value::as_str)
      .and_then(|source| serde_json::from_str::<Value>(source).ok())
      .expect("complete legacy SOT metadata");
    assert_eq!(legacy_sot.pointer("/tags/0").and_then(Value::as_str), Some("email"));
    assert_eq!(legacy_sot.pointer("/confidence").and_then(Value::as_f64), Some(0.9));
    assert_eq!(
      legacy_sot.pointer("/expires").and_then(Value::as_str),
      Some("2027-12-31")
    );
    assert_eq!(
      legacy_sot.pointer("/supersedes/0").and_then(Value::as_str),
      Some("skill-mail-baseline")
    );
    assert_eq!(
      legacy_sot.pointer("/companion").and_then(Value::as_str),
      Some("skill-email-account")
    );
    assert_eq!(
      legacy_sot.pointer("/published/0/published_at").and_then(Value::as_str),
      Some("2026-12-03T00:00:00Z")
    );
  }

  #[tokio::test]
  async fn skill_protocol_lists_complete_legacy_and_bundle_manifests() {
    let (state_dir, pointer) = bundle_skill_snapshot();
    let session = Arc::new(Mutex::new(SessionSlot::empty()));
    let initialize = skill_protocol_call(0, "initialize", json!({}), &pointer, &session).await;
    assert_eq!(
      initialize
        .pointer("/result/capabilities/resources/listChanged")
        .and_then(Value::as_bool),
      Some(false)
    );
    assert!(
      initialize
        .pointer("/result/capabilities/extensions/io.modelcontextprotocol~1skills")
        .is_some()
    );

    let listing = skill_protocol_call(1, "skills/list", json!({}), &pointer, &session).await;
    let skills = listing
      .pointer("/result/skills")
      .and_then(Value::as_array)
      .unwrap_or_else(|| panic!("complete skill manifest response: {listing}"));
    assert_eq!(skills.len(), 2);
    let bundle_entry = skills
      .iter()
      .find(|entry| entry.get("uri").and_then(Value::as_str) == Some(TEST_BUNDLE_URI))
      .expect("bundle manifest entry");
    let resource_uris = bundle_entry
      .get("resources")
      .and_then(Value::as_array)
      .expect("bundle resources")
      .iter()
      .filter_map(|resource| resource.get("uri").and_then(Value::as_str))
      .collect::<Vec<_>>();
    assert_eq!(resource_uris.len(), 3);
    assert!(resource_uris.contains(&TEST_BUNDLE_URI));
    let resources = skill_protocol_call(6, "resources/list", json!({}), &pointer, &session).await;
    assert_eq!(
      resources
        .pointer("/result/resources")
        .and_then(Value::as_array)
        .map(Vec::len),
      Some(4)
    );
    assert_eq!(
      resources
        .pointer("/result/resources")
        .and_then(Value::as_array)
        .and_then(|resources| resources
          .iter()
          .find(|resource| resource.get("uri").and_then(Value::as_str) == Some(TEST_BUNDLE_URI)))
        .and_then(|resource| resource.get("name"))
        .and_then(Value::as_str),
      Some("sample-bundle")
    );
    let legacy = skills
      .iter()
      .find(|entry| {
        entry
          .get("uri")
          .and_then(Value::as_str)
          .is_some_and(|uri| uri.contains("check-email"))
      })
      .expect("legacy view");
    assert_legacy_sot(legacy);
    assert_eq!(
      legacy
        .pointer("/resources/0/uri")
        .and_then(Value::as_str)
        .unwrap()
        .rsplit('/')
        .next(),
      Some("SKILL.md")
    );

    fs::remove_dir_all(state_dir).expect("remove isolated snapshot fixture");
  }

  #[tokio::test]
  async fn skill_protocol_reads_bundle_resources_and_rejects_stale_uris() {
    let (state_dir, pointer) = bundle_skill_snapshot();
    let session = Arc::new(Mutex::new(SessionSlot::empty()));
    let get = skill_protocol_call(2, "skills/get", json!({"uri":TEST_BUNDLE_URI}), &pointer, &session).await;
    assert_eq!(
      get.pointer("/result/skill/uri").and_then(Value::as_str),
      Some(TEST_BUNDLE_URI)
    );
    let reference_uri = "skill://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/sample-bundle/references/guide.md";
    let reference = skill_protocol_call(3, "resources/read", json!({"uri":reference_uri}), &pointer, &session).await;
    assert_eq!(
      reference.pointer("/result/contents/0/text").and_then(Value::as_str),
      Some("A synthetic reference.\n")
    );
    let asset_uri = "skill://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/sample-bundle/assets/data.bin";
    let asset = skill_protocol_call(4, "resources/read", json!({"uri":asset_uri}), &pointer, &session).await;
    assert_eq!(
      asset.pointer("/result/contents/0/blob").and_then(Value::as_str),
      Some("AP8R")
    );
    let stale = skill_protocol_call(
      5,
      "resources/read",
      json!({"uri":"skill://bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb/sample-bundle/SKILL.md"}),
      &pointer,
      &session,
    )
    .await;
    assert_eq!(stale.pointer("/error/code").and_then(Value::as_i64), Some(-32001));
    fs::remove_dir_all(state_dir).expect("remove isolated snapshot fixture");
  }

  #[tokio::test]
  #[allow(clippy::too_many_lines)]
  async fn skill_protocol_round_trips_through_generated_stdio_client_and_broker() {
    let (state_dir, _pointer) = bundle_skill_snapshot();
    let _state_cleanup = BrokerStateCleanup(state_dir.clone());
    let session = Arc::new(Mutex::new(SessionSlot::empty()));
    let (broker, launcher) = Broker::start(&state_dir, &repository_root(), session).expect("synthetic broker starts");
    let mut client = BrokerWireClient::start(&launcher);

    let initialized = client
      .request(
        1,
        "initialize",
        json!({
          "protocolVersion":"2024-11-05",
          "capabilities":{"extensions":{"io.modelcontextprotocol/skills":{}}},
          "clientInfo":{"name":"sot-wire-test","version":"0.1.0"}
        }),
      )
      .await;
    assert_eq!(
      initialized
        .pointer("/result/capabilities/extensions/io.modelcontextprotocol~1skills")
        .and_then(Value::as_object)
        .map(serde_json::Map::is_empty),
      Some(true)
    );
    client.notification("notifications/initialized", json!({})).await;

    let listing = client.request(2, "skills/list", json!({})).await;
    let skills = listing
      .pointer("/result/skills")
      .and_then(Value::as_array)
      .expect("wire listing returns the complete skill manifest");
    let bundle = skills
      .iter()
      .find(|entry| entry.get("uri").and_then(Value::as_str) == Some(TEST_BUNDLE_URI))
      .expect("wire listing includes the public synthetic bundle");
    assert_eq!(skills.len(), 2, "private skills are not listed");
    assert!(!listing.to_string().contains("Private body must not appear"));
    assert!(!listing.to_string().contains("skill-hidden"));

    let fetched = client.request(3, "skills/get", json!({"uri":TEST_BUNDLE_URI})).await;
    assert_eq!(
      fetched.pointer("/result/skill/uri").and_then(Value::as_str),
      Some(TEST_BUNDLE_URI)
    );

    let skill_uri = TEST_BUNDLE_URI;
    let skill = client.request(4, "resources/read", json!({"uri":skill_uri})).await;
    let skill_path =
      state_dir.join("source-of-truth-memory.fixture/source/library/public/skills/sample-bundle/SKILL.md");
    let skill_bytes = fs::read(skill_path).expect("read synthetic SKILL.md fixture");
    assert_eq!(
      skill.pointer("/result/contents/0/text").and_then(Value::as_str),
      Some(std::str::from_utf8(&skill_bytes).expect("SKILL.md is UTF-8"))
    );
    let skill_resource = bundle
      .pointer("/resources")
      .and_then(Value::as_array)
      .and_then(|resources| {
        resources
          .iter()
          .find(|resource| resource.get("uri").and_then(Value::as_str) == Some(skill_uri))
      })
      .expect("manifest includes root SKILL.md");
    let skill_digest = wire_digest(&skill_bytes);
    assert_eq!(
      skill_resource.get("size").and_then(Value::as_u64),
      Some(skill_bytes.len() as u64)
    );
    assert_eq!(
      skill_resource.get("digest").and_then(Value::as_str),
      Some(skill_digest.as_str())
    );

    let listed_resources = client.request(5, "resources/list", json!({})).await;
    let resources = listed_resources
      .pointer("/result/resources")
      .and_then(Value::as_array)
      .expect("wire resource listing returns all resources");
    assert_eq!(resources.len(), 4);
    assert!(!listed_resources.to_string().contains("Private body must not appear"));
    assert_eq!(
      resources
        .iter()
        .find(|resource| resource.get("uri").and_then(Value::as_str) == Some(TEST_BUNDLE_URI))
        .and_then(|resource| resource.get("name"))
        .and_then(Value::as_str),
      Some("sample-bundle")
    );

    let reference_uri = "skill://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/sample-bundle/references/guide.md";
    let reference = client.request(6, "resources/read", json!({"uri":reference_uri})).await;
    let reference_bytes = b"A synthetic reference.\n";
    assert_eq!(
      reference.pointer("/result/contents/0/text").and_then(Value::as_str),
      Some(std::str::from_utf8(reference_bytes).expect("reference is UTF-8"))
    );
    let reference_resource = bundle
      .pointer("/resources")
      .and_then(Value::as_array)
      .and_then(|resources| {
        resources
          .iter()
          .find(|resource| resource.get("uri").and_then(Value::as_str) == Some(reference_uri))
      })
      .expect("manifest includes the reference resource");
    let reference_digest = wire_digest(reference_bytes);
    assert_eq!(
      reference_resource.get("size").and_then(Value::as_u64),
      Some(reference_bytes.len() as u64)
    );
    assert_eq!(
      reference_resource.get("digest").and_then(Value::as_str),
      Some(reference_digest.as_str())
    );

    let asset_uri = "skill://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/sample-bundle/assets/data.bin";
    let asset = client.request(7, "resources/read", json!({"uri":asset_uri})).await;
    let asset_bytes = [0_u8, 255, 17];
    assert_eq!(
      asset.pointer("/result/contents/0/blob").and_then(Value::as_str),
      Some("AP8R")
    );
    let asset_resource = bundle
      .pointer("/resources")
      .and_then(Value::as_array)
      .and_then(|resources| {
        resources
          .iter()
          .find(|resource| resource.get("uri").and_then(Value::as_str) == Some(asset_uri))
      })
      .expect("manifest includes the binary asset");
    let asset_digest = wire_digest(&asset_bytes);
    assert_eq!(
      asset_resource.get("size").and_then(Value::as_u64),
      Some(asset_bytes.len() as u64)
    );
    assert_eq!(
      asset_resource.get("digest").and_then(Value::as_str),
      Some(asset_digest.as_str())
    );

    let private = client
      .request(
        8,
        "resources/read",
        json!({"uri":"skill://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/hidden-private/SKILL.md"}),
      )
      .await;
    assert_eq!(private.pointer("/error/code").and_then(Value::as_i64), Some(-32602));
    assert!(!private.to_string().contains("Private body must not appear"));

    fs::write(
      state_dir.join("source-of-truth-memory.fixture/snapshot.commit"),
      format!("{}\n", "b".repeat(40)),
    )
    .expect("advance the synthetic active snapshot commit");
    let stale = client.request(9, "skills/get", json!({"uri":TEST_BUNDLE_URI})).await;
    assert_eq!(stale.pointer("/error/code").and_then(Value::as_i64), Some(-32001));

    client.stop().await;
    drop(broker);
  }

  #[tokio::test]
  async fn public_skill_selection_rejects_nonempty_and_nonobject_arguments() {
    let (state_dir, pointer, _) = public_skill_snapshot();
    let session = Arc::new(Mutex::new(SessionSlot::empty()));
    for arguments in [
      json!({"visibility":"private"}),
      json!({"id":"skill-a", "visibility":"private"}),
      json!({"id":"skill-A"}),
      json!({"id":"skill-"}),
      json!({"id":null}),
      json!({"id":"skill-a--b"}),
      json!([]),
      json!("private"),
      json!(false),
      json!(0),
      Value::Null,
    ] {
      let received = dispatch_tool_call(
        Value::from(1),
        "sot_skills_select",
        arguments,
        Arc::clone(&session),
        pointer.clone(),
      )
      .await;
      assert!(received.get("result").is_none());
      assert!(
        received
          .pointer("/error/message")
          .and_then(Value::as_str)
          .is_some_and(|message| message.contains("fixed to public"))
      );
    }
    fs::remove_dir_all(state_dir).expect("remove isolated snapshot fixture");
  }

  async fn materialize_skill_for_test(launcher: PathBuf, destination: PathBuf) -> StdResult<PathBuf, String> {
    spawn_blocking(move || {
      super::super::skills::materialize_public_skill_bundle(&launcher, "sample-bundle", &destination)
    })
    .await
    .expect("materialization worker completes")
  }

  fn collect_materialized_paths(root: &Path, directory: &Path, paths: &mut Vec<String>) {
    for entry in fs::read_dir(directory).expect("read materialized directory") {
      let entry = entry.expect("read materialized directory entry");
      let path = entry.path();
      let file_type = entry.file_type().expect("inspect materialized entry type");
      if file_type.is_dir() {
        collect_materialized_paths(root, &path, paths);
      } else {
        assert!(file_type.is_file(), "materializer output is a regular file");
        paths.push(
          path
            .strip_prefix(root)
            .expect("materialized path is under its bundle root")
            .to_str()
            .expect("materialized path is UTF-8")
            .to_owned(),
        );
      }
    }
  }

  async fn bundle_manifest_resources(launcher: &Path) -> Vec<(String, String, u64)> {
    let mut wire_client = BrokerWireClient::start(launcher);
    let initialized = wire_client
      .request(
        1,
        "initialize",
        json!({
          "protocolVersion":"2024-11-05",
          "capabilities":{},
          "clientInfo":{"name":"materializer-test","version":"0.1.0"}
        }),
      )
      .await;
    assert!(initialized.get("error").is_none());
    wire_client.notification("notifications/initialized", json!({})).await;
    let listing = wire_client.request(2, "skills/list", json!({})).await;
    let skills = listing
      .pointer("/result/skills")
      .and_then(Value::as_array)
      .expect("broker returns the skill manifest");
    let bundle = skills
      .iter()
      .find(|entry| entry.get("uri").and_then(Value::as_str) == Some(TEST_BUNDLE_URI))
      .expect("manifest contains the synthetic bundle");
    let root_uri = bundle
      .get("uri")
      .and_then(Value::as_str)
      .expect("bundle URI is present");
    let resource_prefix = root_uri.strip_suffix("SKILL.md").expect("bundle URI ends in SKILL.md");
    let manifest_resources = bundle
      .get("resources")
      .and_then(Value::as_array)
      .expect("bundle manifest contains resources")
      .iter()
      .map(|resource| {
        let uri = resource
          .get("uri")
          .and_then(Value::as_str)
          .expect("resource URI is present");
        let relative_path = uri
          .strip_prefix(resource_prefix)
          .expect("resource belongs to the bundle");
        let digest = resource
          .get("digest")
          .and_then(Value::as_str)
          .expect("resource digest is present")
          .to_owned();
        let size = resource
          .get("size")
          .and_then(Value::as_u64)
          .expect("resource size is present");
        (relative_path.to_owned(), digest, size)
      })
      .collect::<Vec<_>>();
    assert_eq!(
      manifest_resources.len(),
      3,
      "fixture manifest has root, text, and binary resources"
    );
    wire_client.stop().await;
    manifest_resources
  }

  #[tokio::test]
  async fn public_skill_materialization_publishes_verified_bundle_without_overwrite() {
    let (state_dir, _pointer) = bundle_skill_snapshot();
    let _cleanup = BrokerStateCleanup(state_dir.clone());
    let codex_home = state_dir.join("codex-home");
    let output_parent = codex_home.join("skills");
    fs::create_dir_all(&output_parent).expect("create synthetic client skills directory");
    let destination = output_parent.join("sample-bundle");
    let session = Arc::new(Mutex::new(SessionSlot::empty()));
    let (broker, launcher) = Broker::start(&state_dir, &repository_root(), session).expect("synthetic broker starts");

    let manifest_resources = bundle_manifest_resources(&launcher).await;

    let path = materialize_skill_for_test(launcher.clone(), destination.clone())
      .await
      .expect("active public bundle materializes");
    assert_eq!(path, destination);
    let mut actual_paths = Vec::new();
    collect_materialized_paths(&destination, &destination, &mut actual_paths);
    actual_paths.sort();
    let mut manifest_paths = manifest_resources
      .iter()
      .map(|(relative, _, _)| relative.clone())
      .collect::<Vec<_>>();
    manifest_paths.sort();
    assert_eq!(
      actual_paths, manifest_paths,
      "Codex skills destination has exactly the manifest path set"
    );
    for (relative, expected_digest, expected_size) in &manifest_resources {
      let written = fs::read(destination.join(relative)).expect("materialized resource exists");
      assert_eq!(
        written.len() as u64,
        *expected_size,
        "resource size matches manifest: {relative}"
      );
      assert_eq!(
        wire_digest(&written),
        *expected_digest,
        "resource SHA-256 matches manifest: {relative}"
      );
    }
    assert!(!destination.join("private").exists());

    let original_skill = fs::read(destination.join("SKILL.md")).expect("read installed root skill");
    assert!(
      materialize_skill_for_test(launcher.clone(), destination.clone())
        .await
        .is_err(),
      "materialization must not replace an existing destination"
    );
    assert_eq!(
      fs::read(destination.join("SKILL.md")).expect("existing skill remains"),
      original_skill
    );
    assert_eq!(
      fs::read_dir(&output_parent)
        .expect("read output parent")
        .filter_map(StdResult::ok)
        .count(),
      1,
      "failed publication leaves no staging directory"
    );

    let linked_parent = state_dir.join("linked-skills");
    symlink(&output_parent, &linked_parent).expect("create output parent symlink");
    assert!(
      materialize_skill_for_test(launcher.clone(), linked_parent.join("sample-bundle"))
        .await
        .is_err(),
      "materializer refuses a symlinked output parent"
    );

    drop(broker);
  }

  #[tokio::test]
  async fn public_skill_exact_read_requires_the_matching_snapshot() {
    let (state_dir, pointer, public_source) = public_skill_snapshot();
    let session = Arc::new(Mutex::new(SessionSlot::empty()));

    let unpinned = dispatch_tool_call(
      Value::from(1),
      "bm_read",
      json!({"identifier":"public/skills/check-email.md","exact_source":true}),
      Arc::clone(&session),
      pointer.clone(),
    )
    .await;
    assert!(unpinned.get("result").is_none());
    assert!(
      unpinned
        .pointer("/error/message")
        .and_then(Value::as_str)
        .unwrap()
        .contains("requires expected_snapshot_commit")
    );

    let exact = dispatch_tool_call(
      Value::from(2),
      "bm_read",
      json!({"identifier":"public/skills/check-email.md","exact_source":true,"expected_snapshot_commit":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}),
      Arc::clone(&session),
      pointer.clone(),
    )
    .await;
    assert_eq!(
      exact.pointer("/result/content/0/text").and_then(Value::as_str),
      Some(std::str::from_utf8(&public_source).expect("UTF-8 skill source"))
    );
    let mut expected_digest = String::with_capacity(64);
    for byte in Sha256::digest(&public_source) {
      write!(&mut expected_digest, "{byte:02x}").expect("write digest to string");
    }
    assert_eq!(
      exact
        .pointer("/result/structuredContent/source_sha256")
        .and_then(Value::as_str),
      Some(expected_digest.as_str())
    );

    let mismatched = dispatch_tool_call(
      Value::from(3),
      "bm_read",
      json!({"identifier":"public/skills/check-email.md","exact_source":true,"expected_snapshot_commit":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"}),
      Arc::clone(&session),
      pointer.clone(),
    )
    .await;
    assert!(mismatched.get("result").is_none());
    assert!(
      mismatched
        .pointer("/error/message")
        .and_then(Value::as_str)
        .unwrap()
        .contains("snapshot changed")
    );

    let private_exact = dispatch_tool_call(
      Value::from(4),
      "bm_read",
      json!({"identifier":"private/skills/hidden.md","exact_source":true,"expected_snapshot_commit":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}),
      Arc::clone(&session),
      pointer.clone(),
    )
    .await;
    assert!(private_exact.get("result").is_none());
    assert!(
      private_exact
        .pointer("/error/message")
        .and_then(Value::as_str)
        .unwrap()
        .contains("limited to Markdown")
    );

    fs::remove_dir_all(state_dir).expect("remove isolated snapshot fixture");
  }

  #[tokio::test]
  async fn public_skill_exact_read_rejects_inactive_and_mismatched_skills() {
    let (state_dir, pointer, _) = public_skill_snapshot();
    let session = Arc::new(Mutex::new(SessionSlot::empty()));
    let source_root = PathBuf::from(read_to_string(&pointer).expect("read active launcher"))
      .parent()
      .expect("snapshot generation")
      .join("source/library");
    let draft = source_root.join("public/skills/draft.md");
    fs::write(
      draft,
      "---\nid: skill-draft\ntype: skill\ntitle: Draft\nvisibility: public\nlifecycle: active\nstatus: draft\ndescription: Draft workflow.\ntools: []\nagents: []\nsecrets: []\nversion: 1\n---\n\nDraft body.\n",
    )
    .expect("write synthetic draft skill");
    let draft_exact = dispatch_tool_call(
      Value::from(5),
      "bm_read",
      json!({"identifier":"public/skills/draft.md","exact_source":true,"expected_snapshot_commit":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}),
      Arc::clone(&session),
      pointer.clone(),
    )
    .await;
    assert!(draft_exact.get("result").is_none());
    assert!(
      draft_exact
        .pointer("/error/message")
        .and_then(Value::as_str)
        .unwrap()
        .contains("not an active public skill")
    );

    let mismatch_path = source_root.join("public/skills/mismatch.md");
    fs::write(
      mismatch_path,
      "---\nid: skill-mismatch\ntype: skill\ntitle: Mismatch\nvisibility: private\nlifecycle: active\nstatus: active\ndescription: Wrong placement.\ntools: []\nagents: []\nsecrets: []\nversion: 1\n---\n\nWrong body.\n",
    )
    .expect("write synthetic visibility mismatch");
    let visibility_mismatch = dispatch_tool_call(
      Value::from(6),
      "bm_read",
      json!({"identifier":"public/skills/mismatch.md","exact_source":true,"expected_snapshot_commit":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}),
      Arc::clone(&session),
      pointer,
    )
    .await;
    assert!(visibility_mismatch.get("result").is_none());
    assert!(
      visibility_mismatch
        .pointer("/error/message")
        .and_then(Value::as_str)
        .unwrap()
        .contains("skill selection failed")
    );
    fs::remove_dir_all(state_dir).expect("remove isolated snapshot fixture");
  }

  #[tokio::test]
  async fn oversized_skill_selection_blocks_listing_but_exact_reads_stay_bounded() {
    let (state_dir, pointer, public_source) = public_skill_snapshot();
    let source_root = PathBuf::from(read_to_string(&pointer).expect("read active launcher"))
      .parent()
      .expect("snapshot generation")
      .join("source/library");
    for index in 0..20 {
      let path = source_root.join(format!("public/skills/long-{index}.md"));
      fs::write(
        path,
        format!(
          "---\nid: skill-long-{index}\ntype: skill\ntitle: Long\nvisibility: public\nlifecycle: active\nstatus: active\ndescription: {}\ntools: []\nagents: []\nsecrets: []\nversion: 1\n---\n\nLong synthetic body.\n",
          "x".repeat(512)
        ),
      )
      .expect("write bounded synthetic skill");
    }
    let session = Arc::new(Mutex::new(SessionSlot::empty()));
    let listing = dispatch_tool_call(
      Value::from(1),
      "sot_skills_select",
      json!({}),
      Arc::clone(&session),
      pointer.clone(),
    )
    .await;
    assert!(listing.get("result").is_none());
    assert!(
      listing
        .pointer("/error/message")
        .and_then(Value::as_str)
        .unwrap()
        .contains("8192-byte limit")
    );

    let exact = dispatch_tool_call(
      Value::from(2),
      "bm_read",
      json!({"identifier":"public/skills/check-email.md","exact_source":true,"expected_snapshot_commit":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}),
      session,
      pointer,
    )
    .await;
    assert_eq!(
      exact.pointer("/result/content/0/text").and_then(Value::as_str),
      Some(std::str::from_utf8(&public_source).expect("UTF-8 skill source"))
    );
    fs::remove_dir_all(state_dir).expect("remove isolated snapshot fixture");
  }

  #[tokio::test]
  async fn exact_skill_selection_and_read_work_with_more_than_fifty_active_skills() {
    let (state_dir, pointer, public_source) = public_skill_snapshot();
    let source_root = PathBuf::from(read_to_string(&pointer).expect("read active launcher"))
      .parent()
      .expect("snapshot generation")
      .join("source/library");
    write_large_skill_catalogue(&source_root);
    let session = Arc::new(Mutex::new(SessionSlot::empty()));
    let listing = dispatch_tool_call(
      Value::from(1),
      "sot_skills_select",
      json!({}),
      Arc::clone(&session),
      pointer.clone(),
    )
    .await;
    assert_eq!(
      listing.pointer("/error/message").and_then(Value::as_str),
      Some("skill selection failed; check the active public skills metadata")
    );
    let output = Command::new("python3")
      .arg(repository_root().join("build/select-skills.py"))
      .arg("--vault-root")
      .arg(&source_root)
      .output()
      .expect("run synthetic selector");
    assert!(!output.status.success());
    assert!(String::from_utf8_lossy(&output.stderr).contains("more than 50 active public skills"));

    let selected = dispatch_tool_call(
      Value::from(2),
      "sot_skills_select",
      json!({"id":"skill-check-email"}),
      Arc::clone(&session),
      pointer.clone(),
    )
    .await;
    let skills = selected
      .pointer("/result/structuredContent/skills")
      .and_then(Value::as_array)
      .expect("selected skills");
    assert_eq!(skills.len(), 1);
    assert_eq!(skills[0].get("id").and_then(Value::as_str), Some("skill-check-email"));
    let selected_path = skills[0].get("path").and_then(Value::as_str).expect("selected path");
    let selected_commit = selected
      .pointer("/result/structuredContent/snapshot_commit")
      .and_then(Value::as_str)
      .expect("selected commit");
    assert_eq!(selected_commit, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");
    let exact = dispatch_tool_call(
      Value::from(3),
      "bm_read",
      json!({"identifier":selected_path,"exact_source":true,"expected_snapshot_commit":selected_commit}),
      Arc::clone(&session),
      pointer.clone(),
    )
    .await;
    assert_eq!(
      exact.pointer("/result/content/0/text").and_then(Value::as_str),
      Some(std::str::from_utf8(&public_source).expect("UTF-8 skill source"))
    );
    let mut digest = String::new();
    for byte in Sha256::digest(&public_source) {
      write!(&mut digest, "{byte:02x}").expect("write digest");
    }
    assert_eq!(
      exact
        .pointer("/result/structuredContent/source_sha256")
        .and_then(Value::as_str),
      Some(digest.as_str())
    );
    assert_eq!(
      exact
        .pointer("/result/structuredContent/snapshot_commit")
        .and_then(Value::as_str),
      Some(selected_commit)
    );

    let new_generation = state_dir.join("source-of-truth-memory.next");
    fs::create_dir_all(new_generation.join("source/library")).expect("create next source");
    let new_launcher = new_generation.join("serve-mcp.sh");
    fs::write(&new_launcher, "#!/bin/sh\n").expect("write next launcher");
    fs::write(new_generation.join("snapshot.commit"), format!("{}\n", "b".repeat(40))).expect("write next commit");
    fs::write(&pointer, new_launcher.as_os_str().as_encoded_bytes()).expect("switch active generation");
    let stale = dispatch_tool_call(
      Value::from(4),
      "bm_read",
      json!({"identifier":selected_path,"exact_source":true,"expected_snapshot_commit":selected_commit}),
      session,
      pointer,
    )
    .await;
    assert!(
      stale
        .pointer("/error/message")
        .and_then(Value::as_str)
        .is_some_and(|message| message.contains("snapshot changed"))
    );
    fs::remove_dir_all(state_dir).expect("remove isolated snapshot fixture");
  }

  fn write_large_skill_catalogue(source_root: &Path) {
    for index in 0..55 {
      let path = source_root.join(format!("public/skills/extra-{index:02}.md"));
      fs::write(
        path,
        format!(
          "---\nid: skill-extra-{index:02}\ntype: skill\ntitle: Extra\nvisibility: public\nlifecycle: active\nstatus: active\ndescription: Extra workflow.\ntools: []\nagents: []\nsecrets: []\nversion: 1\n---\n\nExtra body.\n"
        ),
      )
      .expect("write synthetic skill");
    }
  }

  #[tokio::test]
  async fn skill_selection_validates_id_and_path_boundaries() {
    let (state_dir, pointer, _) = public_skill_snapshot();
    let session = Arc::new(Mutex::new(SessionSlot::empty()));
    for (length, valid) in [(256, true), (257, false)] {
      let id = format!("skill-{}", "a".repeat(length - 6));
      let response = dispatch_tool_call(
        Value::from(5),
        "sot_skills_select",
        json!({"id":id}),
        Arc::clone(&session),
        pointer.clone(),
      )
      .await;
      assert_eq!(response.get("result").is_some(), valid);
    }
    let oversized = format!("public/skills/{}.md", "a".repeat(1024));
    let context = SnapshotContext::active_pointer(pointer.clone());
    let invalid = call_exact_skill_source(
      &session,
      &context,
      &json!({"identifier":oversized,"expected_snapshot_commit":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}),
      None,
    )
    .expect_err("oversized path must be rejected before selector lookup");
    assert_eq!(invalid, "entry path is invalid");
    fs::remove_dir_all(state_dir).expect("remove isolated snapshot fixture");
  }

  fn public_skill_snapshot() -> (PathBuf, PathBuf, Vec<u8>) {
    let (state_dir, launcher, _) = temp_snapshot();
    let source_root = launcher.parent().expect("snapshot generation").join("source/library");
    let public_path = source_root.join("public/skills/check-email.md");
    let public_source = b"---\nid: skill-check-email\ntype: skill\ntitle: Check Email\ncreated: 2025-01-01\nmodified: 2025-01-01\nauthor: manual\nsource_tool: manual\nvisibility: public\nlifecycle: active\nstatus: active\ndescription: Read mail safely.\ntools: [gmail.read]\nagents: [codex]\nsecrets: [GMAIL_TOKEN]\nversion: 1\ncompanion: skill-email-account\nsupersedes: [skill-mail-baseline]\nexpires: 2027-12-31\nconfidence: 0.9\ntags: [email]\npublished:\n  - target: docs\n    url: https://example.invalid/check-email\n    published_at: 2026-12-03T00:00:00Z\n    source_version: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\n---\n\nRead the public workflow.\n";
    fs::create_dir_all(public_path.parent().expect("public skill directory")).expect("create public skill directory");
    fs::write(&public_path, public_source).expect("write synthetic public skill");
    for visibility in ["internal", "private"] {
      let path = source_root.join(format!("{visibility}/skills/hidden.md"));
      fs::create_dir_all(path.parent().expect("hidden skill directory")).expect("create hidden skill directory");
      fs::write(
        path,
        format!("---\nid: skill-hidden-{visibility}\ntype: skill\ntitle: Hidden\nvisibility: {visibility}\nlifecycle: active\nstatus: active\ndescription: Hidden workflow.\nversion: 1\n---\n\nPrivate body must not appear.\n"),
      )
      .expect("write synthetic hidden skill");
    }
    let pointer = state_dir.join("current-launcher");
    fs::write(&pointer, launcher.as_os_str().as_encoded_bytes()).expect("write active launcher pointer");
    (state_dir, pointer, public_source.to_vec())
  }

  #[tokio::test]
  async fn explicit_snapshot_context_selects_public_skills_without_a_pointer() {
    let (state_dir, pointer, public_source) = public_skill_snapshot();
    let launcher = PathBuf::from(read_to_string(&pointer).expect("read active launcher"));
    fs::remove_file(&pointer).expect("remove active pointer");
    let source_root = launcher.parent().expect("snapshot generation").join("source/library");
    fs::remove_dir_all(source_root.join("internal")).expect("remove internal entries");
    fs::remove_dir_all(source_root.join("private")).expect("remove private entries");
    let snapshot =
      ResolvedSnapshot::from_generation(&state_dir, &launcher, "The explicit snapshot has no source tree.")
        .expect("resolve explicit snapshot");
    let context = SnapshotContext {
      launcher_pointer: None,
      explicit_snapshot: Some(snapshot),
    };
    let (selector, skills_selector, project_map) = selector_resources();
    let session = Arc::new(Mutex::new(SessionSlot::empty()));

    let selected = dispatch_with_snapshot_context(
      json!({
        "jsonrpc":"2.0",
        "id":1,
        "method":"tools/call",
        "params":{"name":"sot_skills_select","arguments":{}}
      }),
      BrokerAccess::owner_vault(Arc::clone(&session)),
      context.clone(),
      selector.clone(),
      skills_selector.clone(),
      project_map.clone(),
    )
    .await
    .expect("selection returns a response");
    assert_eq!(
      selected
        .pointer("/result/structuredContent/snapshot_commit")
        .and_then(Value::as_str),
      Some("aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa")
    );
    assert_eq!(
      selected
        .pointer("/result/structuredContent/skills/0/id")
        .and_then(Value::as_str),
      Some("skill-check-email")
    );
    assert_eq!(
      selected
        .pointer("/result/structuredContent/skills")
        .and_then(Value::as_array)
        .map(Vec::len),
      Some(1)
    );

    let exact = dispatch_with_snapshot_context(
      json!({
        "jsonrpc":"2.0",
        "id":2,
        "method":"tools/call",
        "params":{"name":"bm_read","arguments":{
          "identifier":"public/skills/check-email.md",
          "exact_source":true,
          "expected_snapshot_commit":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"
        }}
      }),
      BrokerAccess::owner_vault(Arc::clone(&session)),
      context,
      selector,
      skills_selector,
      project_map,
    )
    .await
    .expect("exact read returns a response");
    assert_eq!(
      exact.pointer("/result/content/0/text").and_then(Value::as_str),
      Some(std::str::from_utf8(&public_source).expect("source is UTF-8"))
    );
    assert!(!pointer.exists());
    fs::remove_dir_all(state_dir).expect("remove isolated snapshot fixture");
  }

  #[tokio::test]
  #[allow(clippy::too_many_lines)]
  async fn synthetic_public_skills_policy_persists_and_fails_closed_across_stdio_requests() {
    let (state_dir, pointer, public_source) = public_skill_snapshot();
    let launcher = PathBuf::from(read_to_string(&pointer).expect("read active launcher"));
    fs::remove_file(&pointer).expect("remove active pointer");
    let snapshot =
      ResolvedSnapshot::from_generation(&state_dir, &launcher, "The explicit snapshot has no source tree.")
        .expect("resolve explicit snapshot");
    let context = SnapshotContext {
      launcher_pointer: None,
      explicit_snapshot: Some(snapshot),
    };
    let (selector, skills_selector, project_map) = selector_resources();
    let session = Arc::new(Mutex::new(SessionSlot::empty()));
    let (client, server) = tokio::io::duplex(64 * 1024);
    let (server_reader, server_writer) = split(server);
    let server_task = tokio::spawn(serve_mcp_stream(
      server_reader,
      server_writer,
      BrokerRequestContext {
        access: BrokerAccess::synthetic_public_skills(Arc::clone(&session)),
        snapshot: context,
        selector,
        skills_selector,
        project_map,
        public_binding: None,
      },
      None,
    ));
    let (client_reader, mut client_writer) = split(client);
    let commit = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let skill_uri = format!("skill://{commit}/check-email/SKILL.md");
    let requests = [
      json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"synthetic","version":"1"}}}),
      json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
      json!({"jsonrpc":"2.0","id":2,"method":"skills/list","params":{}}),
      json!({"jsonrpc":"2.0","id":3,"method":"skills/get","params":{"uri":skill_uri}}),
      json!({"jsonrpc":"2.0","id":4,"method":"resources/read","params":{"uri":skill_uri}}),
      json!({"jsonrpc":"2.0","id":5,"method":"skills/get","params":{"uri":format!("skill://{commit}/hidden/SKILL.md")}}),
      json!({"jsonrpc":"2.0","id":6,"method":"tools/list","params":{}}),
      json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"sot_rules_select","arguments":{"project":"source-of-truth"}}}),
      json!({"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"bm_search","arguments":{"query":"private","scope":"owner"}},"scope":"owner"}),
      json!({"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"bm_read","arguments":{"identifier":"private/rules/hidden.md"}}}),
      json!({"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"bm_read","arguments":{"identifier":"private/rules/hidden.md","exact_source":true,"expected_snapshot_commit":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}}}),
      json!({"jsonrpc":"2.0","id":11,"method":"tools/call","params":{"name":"bm_read","arguments":{"identifier":"public/skills/check-email.md","exact_source":true,"expected_snapshot_commit":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}}}),
      json!({"jsonrpc":"2.0","id":12,"method":"tools/call","params":{"name":"sot_skills_select","arguments":{}}}),
      json!({"jsonrpc":"2.0","id":13,"method":"tools/call","params":{"name":"sot_skills_select","arguments":{"visibility":"owner"}}}),
      json!({"jsonrpc":"2.0","id":14,"method":"tools/call","params":{"name":"bm_read","arguments":{"identifier":"public/skills/check-email.md","exact_source":true,"expected_snapshot_commit":"bbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbbb"}}}),
      json!({"jsonrpc":"2.0","id":15,"method":"tools/call","params":{"name":"bm_read","arguments":{"identifier":"public/skills/unlisted.md","exact_source":true,"expected_snapshot_commit":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}}}),
    ];
    for request in requests {
      let mut line = serde_json::to_vec(&request).expect("encode request");
      line.push(b'\n');
      client_writer.write_all(&line).await.expect("write request");
    }
    client_writer.shutdown().await.expect("close request stream");

    let mut output = TokioBufReader::new(client_reader);
    let mut responses = Vec::new();
    let mut line = String::new();
    while output.read_line(&mut line).await.expect("read response") != 0 {
      responses.push(serde_json::from_str::<Value>(&line).expect("valid JSON response"));
      line.clear();
    }
    server_task
      .await
      .expect("stdio broker task joins")
      .expect("stdio broker completes");

    assert_eq!(responses.len(), 15, "notifications do not receive responses");
    assert_eq!(responses[0].get("id").and_then(Value::as_u64), Some(1));
    assert_eq!(responses[1].get("id").and_then(Value::as_u64), Some(2));
    assert_eq!(
      responses[1]
        .pointer("/result/skills/0/frontmatter/name")
        .and_then(Value::as_str),
      Some("check-email")
    );
    assert_eq!(
      responses[1]
        .pointer("/result/skills")
        .and_then(Value::as_array)
        .map(Vec::len),
      Some(1)
    );
    assert_eq!(
      responses[2]
        .pointer("/result/skill/frontmatter/name")
        .and_then(Value::as_str),
      Some("check-email")
    );
    assert!(
      responses[3]
        .pointer("/result/contents/0/text")
        .and_then(Value::as_str)
        .is_some_and(|text| text.contains("Read the public workflow."))
    );
    assert!(responses[4].pointer("/error/message").and_then(Value::as_str).is_some());
    let public_tools: Vec<&str> = responses[5]
      .pointer("/result/tools")
      .and_then(Value::as_array)
      .expect("public tool list")
      .iter()
      .filter_map(|tool| tool.get("name").and_then(Value::as_str))
      .collect();
    assert_eq!(public_tools, ["bm_read", "sot_skills_select"]);
    for response in &responses[6..10] {
      assert!(response.pointer("/error/message").and_then(Value::as_str).is_some());
    }
    assert_eq!(
      responses[10].pointer("/result/content/0/text").and_then(Value::as_str),
      Some(std::str::from_utf8(&public_source).expect("synthetic skill source is UTF-8"))
    );
    assert_eq!(
      responses[11]
        .pointer("/result/structuredContent/skills/0/path")
        .and_then(Value::as_str),
      Some("public/skills/check-email.md")
    );
    assert!(
      responses[12]
        .pointer("/error/message")
        .and_then(Value::as_str)
        .is_some()
    );
    assert!(
      responses[13]
        .pointer("/error/message")
        .and_then(Value::as_str)
        .is_some_and(|message| message.contains("snapshot changed"))
    );
    assert!(
      responses[14]
        .pointer("/error/message")
        .and_then(Value::as_str)
        .is_some_and(|message| message.contains("not an active public skill"))
    );
    assert!(
      session.lock().expect("synthetic public session lock").session.is_none(),
      "the snapshot-only policy must not start a Basic Memory session"
    );
    let output = serde_json::to_string(&responses).expect("encode responses");
    assert!(!output.contains("Private body must not appear."));
    assert!(!pointer.exists());
    fs::remove_dir_all(state_dir).expect("remove isolated snapshot fixture");
  }

  #[tokio::test]
  async fn owner_scope_keeps_the_full_tool_list_on_stdio_stream() {
    let (state_dir, pointer, _) = public_skill_snapshot();
    let launcher = PathBuf::from(read_to_string(&pointer).expect("read active launcher"));
    fs::remove_file(&pointer).expect("remove active pointer");
    let snapshot =
      ResolvedSnapshot::from_generation(&state_dir, &launcher, "The explicit snapshot has no source tree.")
        .expect("resolve explicit snapshot");
    let context = SnapshotContext {
      launcher_pointer: None,
      explicit_snapshot: Some(snapshot),
    };
    let (selector, skills_selector, project_map) = selector_resources();
    let session = Arc::new(Mutex::new(SessionSlot::empty()));
    let (client, server) = tokio::io::duplex(64 * 1024);
    let (server_reader, server_writer) = split(server);
    let server_task = tokio::spawn(serve_mcp_stream(
      server_reader,
      server_writer,
      BrokerRequestContext {
        access: BrokerAccess::owner_vault(session),
        snapshot: context,
        selector,
        skills_selector,
        project_map,
        public_binding: None,
      },
      Some(5),
    ));
    let (client_reader, mut client_writer) = split(client);
    let commit = "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa";
    let skill_uri = format!("skill://{commit}/check-email/SKILL.md");
    for request in [
      json!({"jsonrpc":"2.0","id":1,"method":"skills/list","params":{}}),
      json!({"jsonrpc":"2.0","id":2,"method":"skills/get","params":{"uri":skill_uri}}),
      json!({"jsonrpc":"2.0","id":3,"method":"resources/list","params":{}}),
      json!({"jsonrpc":"2.0","id":4,"method":"resources/read","params":{"uri":skill_uri}}),
      json!({"jsonrpc":"2.0","id":5,"method":"tools/list","params":{}}),
    ] {
      let mut line = serde_json::to_vec(&request).expect("encode owner request");
      line.push(b'\n');
      client_writer.write_all(&line).await.expect("write owner request");
    }
    client_writer.shutdown().await.expect("close request stream");

    let mut output = TokioBufReader::new(client_reader);
    let mut responses = Vec::new();
    let mut line = String::new();
    while output.read_line(&mut line).await.expect("read owner response") != 0 {
      responses.push(serde_json::from_str::<Value>(&line).expect("owner response is JSON"));
      line.clear();
    }
    server_task
      .await
      .expect("stdio broker task joins")
      .expect("stdio broker completes");
    assert_eq!(responses.len(), 5);
    assert_eq!(
      responses[0]
        .pointer("/result/skills/0/frontmatter/name")
        .and_then(Value::as_str),
      Some("check-email")
    );
    assert_eq!(
      responses[1]
        .pointer("/result/skill/frontmatter/name")
        .and_then(Value::as_str),
      Some("check-email")
    );
    assert!(
      responses[2]
        .pointer("/result/resources/0/uri")
        .and_then(Value::as_str)
        .is_some_and(|uri| uri == skill_uri)
    );
    assert!(
      responses[3]
        .pointer("/result/contents/0/text")
        .and_then(Value::as_str)
        .is_some_and(|text| text.contains("Read the public workflow."))
    );
    let tool_names: Vec<&str> = responses[4]
      .pointer("/result/tools")
      .and_then(Value::as_array)
      .expect("owner tool list")
      .iter()
      .filter_map(|tool| tool.get("name").and_then(Value::as_str))
      .collect();
    assert_eq!(
      tool_names,
      ["bm_search", "bm_read", "sot_rules_select", "sot_skills_select"]
    );
    fs::remove_dir_all(state_dir).expect("remove isolated snapshot fixture");
  }

  #[test]
  fn explicit_snapshot_reconnect_revalidates_its_generation() {
    let (state_dir, launcher, _) = temp_snapshot();
    let snapshot =
      ResolvedSnapshot::from_generation(&state_dir, &launcher, "The explicit snapshot has no source tree.")
        .expect("resolve explicit snapshot");
    let context = SnapshotContext {
      launcher_pointer: None,
      explicit_snapshot: Some(snapshot),
    };
    fs::write(
      launcher.parent().expect("snapshot generation").join("snapshot.commit"),
      format!("{}\n", "b".repeat(40)),
    )
    .expect("change snapshot generation");

    assert!(context.launcher_for_connect().is_err());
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
    let (selector, skills_selector, project_map) = selector_resources();
    let session = Arc::new(Mutex::new(SessionSlot::empty()));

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
      skills_selector,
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
    let session = Arc::new(Mutex::new(SessionSlot::empty()));
    let (broker, _client) =
      Broker::start(&state_dir, &root, session).expect("broker should start without selector resources");
    assert!(fs::metadata(&broker.socket).is_ok());
    drop(broker);
    fs::remove_dir_all(state_dir).expect("remove isolated fake state");
  }

  #[tokio::test]
  async fn existing_stdio_client_reconnects_after_broker_restart() {
    let state_dir = temp_state_dir();
    let session = Arc::new(Mutex::new(SessionSlot::empty()));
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
    assert_eq!(names, ["bm_search", "bm_read", "sot_rules_select", "sot_skills_select"]);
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
        .is_some_and(|message| message.contains("Only bm_search, bm_read, sot_rules_select, and sot_skills_select"))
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

  fn selector_resources() -> (Option<PathBuf>, Option<PathBuf>, Option<PathBuf>) {
    let root = repository_root();
    (
      Some(root.join("build/select-rules.py")),
      Some(root.join("build/select-skills.py")),
      Some(root.join("build/rule-projects.json")),
    )
  }

  async fn dispatch_tool_call(
    id: Value,
    name: &str,
    arguments: Value,
    session: Arc<Mutex<SessionSlot>>,
    pointer: PathBuf,
  ) -> Value {
    let (selector, skills_selector, project_map) = selector_resources();
    dispatch(
      json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":name,"arguments":arguments}}),
      session,
      pointer,
      selector,
      skills_selector,
      project_map,
    )
    .await
    .expect("tool request returns a response")
  }
}
