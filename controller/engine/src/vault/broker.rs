//! Keeps external stdio clients attached to the active read-only vault session.

use {
  super::{
    MAX_SELECTION_RESULT_BYTES,
    mcp::{
      McpSession,
      SessionSlot,
    },
    proposals::{
      ProposalError,
      ProposalService,
      SubmitProposal,
    },
    public_session_client::{
      PublicMcpSession,
      PublicMcpSessionStartError,
    },
    public_session_owner::{
      ReapStatus,
      SupervisorCleanupOutcome,
    },
    relay::{
      launcher_bytes,
      relay_interpreter,
    },
    rules::select_summaries,
    skills::{
      protocol_result as skill_protocol_result,
      select_summaries as select_skill_summaries,
    },
  },
  crate::__internal::prelude::*,
};

const MAX_OWNER_BUNDLE_SELECTION_RESPONSE_BYTES: usize = 4_000_000;

pub const MAX_REQUEST_BYTES: usize = 3 * 1024 * 1024;
const PUBLIC_SESSION_STOP_TIMEOUT: Duration = Duration::from_secs(12);
const MAX_PUBLIC_SEARCH_RESULTS: usize = 10;
const MAX_PUBLIC_SEARCH_RESPONSE_BYTES: usize = 1024 * 1024;
const MAX_PUBLIC_QUERY_BYTES: usize = 512;
const MAX_PUBLIC_PATH_BYTES: usize = 1024;
const MAX_PUBLIC_CONNECTIONS: usize = 8;
const PUBLIC_CONNECTION_TIMEOUT: Duration = Duration::from_secs(120);
const PUBLIC_BASIC_MEMORY_PROJECT: &str = "sot-public";
const PUBLIC_MCP_REQUEST_TIMEOUT: Duration = Duration::from_secs(30);

type PreparedPublicListener = (
  UnixListener,
  PathBuf,
  PathBuf,
  Arc<File>,
  Option<PathBuf>,
  Option<PathBuf>,
  Option<PathBuf>,
);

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
  /// §4.2 credential store: `Some` on the owner broker, whose socket is no
  /// longer owner-equivalent — every request must present a token.
  tokens: Option<api::tokens::TokenStore>,
  /// §8 agent store: when configured, an agent secret presented as the
  /// Bearer credential binds the request to that agent identity, which
  /// may only call the proposal tools.
  agents: Option<api::agents::AgentStore>,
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
  /// §8: the authenticated agent this request arrived as, when it
  /// presented an agent secret instead of a gateway token. Set
  /// per request by the stream loop; `None` for every other caller.
  agent: Option<api::agents::AgentIdentity>,
  /// §8: the proposal service bound to this vault, when the broker
  /// was started with agent support. Agent requests dispatch
  /// proposal tools against it; gateway requests never see it.
  proposals: Option<ProposalService>,
}

#[derive(Clone)]
struct PublicGenerationState {
  archive: super::public_generation::VerifiedPublicArchive,
  snapshot: SnapshotContext,
  epoch: u64,
  accepting: bool,
  session: Arc<Mutex<PublicSessionSlot>>,
}

struct PublicSessionSlot {
  commit: String,
  epoch: u64,
  client: Option<PublicSessionProcess>,
  cleanup_pending: bool,
  retiring: bool,
  state_lock: Option<Arc<File>>,
  skill_catalog: Option<Arc<Vec<Value>>>,
  bundle_catalog: Option<Arc<String>>,
  rule_catalog: Option<Arc<Vec<Value>>>,
}

enum PublicSessionProcess {
  Ready(PublicMcpSession),
  Failed(PublicMcpSessionStartError),
}

impl PublicSessionSlot {
  fn empty(commit: &str, epoch: u64) -> Self {
    Self {
      commit: commit.to_owned(),
      epoch,
      client: None,
      cleanup_pending: false,
      retiring: false,
      state_lock: None,
      skill_catalog: None,
      bundle_catalog: None,
      rule_catalog: None,
    }
  }

  fn validate(&self, commit: &str, epoch: u64) -> StdResult<(), String> {
    if self.commit != commit || self.epoch != epoch {
      return Err("public session is bound to a stale generation".into());
    }
    if self.cleanup_pending {
      return Err("public session cleanup is still pending".into());
    }
    Ok(())
  }
}

impl BrokerAccess {
  const fn owner_vault(session: Arc<Mutex<SessionSlot>>) -> Self {
    Self {
      policy: BrokerPolicy::OwnerVault,
      session,
      public_generation: None,
      expected_epoch: 0,
      agent: None,
      proposals: None,
    }
  }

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
    let bound_commit = resolved.commit.clone();
    let mut dedicated_session = SessionSlot::empty();
    dedicated_session.identity = Some(super::mcp::SessionIdentity::new(&resolved.launcher, &resolved.commit));
    Ok(Self {
      policy: BrokerPolicy::PublicOnly,
      agent: None,
      proposals: None,
      session: Arc::new(Mutex::new(dedicated_session)),
      public_generation: Some(Arc::new(tokio::sync::Mutex::new(PublicGenerationState {
        archive,
        snapshot,
        epoch: 0,
        accepting: true,
        session: Arc::new(Mutex::new(PublicSessionSlot::empty(&bound_commit, 0))),
      }))),
      expected_epoch: 0,
    })
  }

  async fn suspend_public_session(
    &self,
    archive: &super::public_generation::VerifiedPublicArchive,
    snapshot: &SnapshotContext,
    same_commit: bool,
    deadline: Instant,
  ) -> StdResult<(), String> {
    if self.policy != BrokerPolicy::PublicOnly || snapshot.launcher_pointer.is_some() {
      return Err("public refresh requires an existing explicit public-only scope".into());
    }
    let generation = self
      .public_generation
      .as_ref()
      .ok_or_else(|| "public refresh has no generation binding".to_owned())?;
    let mut active = await_public_deadline(deadline, "public generation lock", generation.lock()).await?;
    if active.epoch != self.expected_epoch {
      return Err("stale public generation epoch".into());
    }
    await_public_deadline(deadline, "candidate archive revalidation", archive.revalidate())
      .await?
      .map_err(|error| format!("candidate public generation could not be revalidated: {error}"))?;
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
      || archive.repository_root() != active.archive.repository_root()
      || archive.vault_path() != active.archive.vault_path()
      || archive.resource_root() != active.archive.resource_root()
      || (same_commit && candidate.commit != current.commit)
    {
      return Err("public refresh candidate does not match the dedicated state and verified archive".into());
    }
    active.accepting = false;
    let slot = Arc::clone(&active.session);
    drop(active);
    wait_and_retire_public_session(slot, deadline).await
  }

  async fn replace_public_binding(
    &self,
    archive: super::public_generation::VerifiedPublicArchive,
    snapshot: SnapshotContext,
    deadline: Instant,
  ) -> StdResult<Self, String> {
    let generation = self
      .public_generation
      .as_ref()
      .ok_or_else(|| "public refresh has no generation binding".to_owned())?;
    let mut active = await_public_deadline(deadline, "public generation lock", generation.lock()).await?;
    if active.epoch != self.expected_epoch || active.accepting {
      return Err("public replacement requires the suspended current generation".into());
    }
    let candidate = snapshot
      .explicit_snapshot
      .as_ref()
      .ok_or_else(|| "public refresh requires an explicit candidate snapshot".to_owned())?;
    let next_epoch = active
      .epoch
      .checked_add(1)
      .ok_or_else(|| "public generation epoch is exhausted".to_owned())?;
    let state_lock = await_public_deadline(deadline, "retired public session slot", async {
      loop {
        if Instant::now() >= deadline {
          return Err("public broker deadline elapsed during retired public session slot".to_owned());
        }
        match active.session.try_lock() {
          Ok(slot) if slot.client.is_some() || slot.cleanup_pending || slot.retiring => {
            return Err("public MCP replacement requires confirmed teardown".to_owned());
          }
          Ok(slot) => return Ok(slot.state_lock.clone()),
          Err(std::sync::TryLockError::WouldBlock) => (),
          Err(std::sync::TryLockError::Poisoned(_)) => return Err("public MCP session slot lock poisoned".to_owned()),
        }
        tokio::time::sleep(Duration::from_millis(10)).await;
      }
    })
    .await??;
    let mut new_session = PublicSessionSlot::empty(&candidate.commit, next_epoch);
    new_session.state_lock = state_lock;
    let mut slot = self
      .session
      .lock()
      .map_err(|error| format!("Public MCP session lock poisoned: {error}"))?;
    if Instant::now() >= deadline {
      return Err("public broker deadline elapsed before replacement binding".into());
    }
    slot.session = None;
    slot.identity = Some(super::mcp::SessionIdentity::new(&candidate.launcher, &candidate.commit));
    drop(slot);
    active.archive = archive;
    active.snapshot = snapshot;
    active.epoch = next_epoch;
    // Detached teardown workers keep the retired slot. They cannot act on the new process.
    active.session = Arc::new(Mutex::new(new_session));
    drop(active);
    Ok(Self {
      expected_epoch: next_epoch,
      ..self.clone()
    })
  }

  async fn pin_public_context(&self) -> Option<(Self, SnapshotContext)> {
    let generation = self.public_generation.as_ref()?.lock().await;
    let access = Self {
      expected_epoch: generation.epoch,
      ..self.clone()
    };
    Some((access, generation.snapshot.clone()))
  }

  #[cfg(test)]
  async fn refresh_public_only(
    &self,
    archive: super::public_generation::VerifiedPublicArchive,
    snapshot: SnapshotContext,
  ) -> StdResult<Self, String> {
    let deadline = Instant::now() + PUBLIC_SESSION_STOP_TIMEOUT;
    self
      .suspend_public_session(&archive, &snapshot, false, deadline)
      .await?;
    let rebound = self.replace_public_binding(archive, snapshot, deadline).await?;
    rebound
      .public_generation
      .as_ref()
      .expect("public generation")
      .lock()
      .await
      .accepting = true;
    Ok(rebound)
  }

  /// Installs a prepared, generation-matched public MCP client without using the owner session.
  ///
  /// The session remains private to this public-only access.
  #[expect(
    clippy::too_many_lines,
    reason = "Keep startup ownership and cleanup in one operation"
  )]
  pub(super) async fn install_prepared_public_session(
    &self,
    config: super::public_session_config::BoundPublicSessionConfig,
    deadline: Instant,
  ) -> StdResult<(), String> {
    if self.policy != BrokerPolicy::PublicOnly {
      return Err("public MCP installation requires PublicOnly scope".into());
    }
    let generation = self
      .public_generation
      .as_ref()
      .ok_or_else(|| "public MCP installation has no generation binding".to_owned())?;
    let active = generation.lock().await;
    if active.epoch != self.expected_epoch {
      return Err("stale public generation epoch".into());
    }
    await_public_deadline(
      deadline,
      "archive revalidation before MCP installation",
      active.archive.revalidate(),
    )
    .await?
    .map_err(|error| format!("verified public generation became stale before MCP installation: {error}"))?;
    let snapshot = active
      .snapshot
      .explicit_snapshot
      .as_ref()
      .ok_or_else(|| "public MCP installation requires an explicit snapshot".to_owned())?;
    let manifest_sha256 = await_public_deadline(
      deadline,
      "manifest revalidation before MCP installation",
      active.archive.manifest_sha256(),
    )
    .await?
    .map_err(|error| format!("verified public manifest could not be revalidated before MCP installation: {error}"))?;
    if config.commit() != snapshot.commit
      || config.commit() != active.archive.commit()
      || config.manifest_sha256() != manifest_sha256
      || config.public_generation().is_empty()
    {
      return Err("prepared public MCP configuration does not match the active generation".into());
    }
    if Instant::now() >= deadline {
      return Err("public MCP installation deadline elapsed before launch".into());
    }
    let slot = Arc::clone(&active.session);
    let (commit, epoch) = (config.commit().to_owned(), active.epoch);
    let skill_catalog = config.skill_catalog();
    let bundle_catalog = config.bundle_catalog();
    let rule_catalog = config.rule_catalog();
    {
      let mut slot = slot
        .try_lock()
        .map_err(|error| format!("Public MCP session slot is busy or poisoned: {error}"))?;
      if slot.commit != commit || slot.epoch != epoch {
        return Err("public MCP slot is stale for the prepared generation".into());
      }
      if slot.client.is_some() || slot.cleanup_pending {
        return Err("an existing public MCP session must be retired before replacement".into());
      }
      slot.cleanup_pending = true;
    }
    let runtime = tokio::runtime::Handle::current();
    drop(active);
    let (result_sender, result_receiver) = tokio::sync::oneshot::channel();
    let (ownership_sender, ownership_receiver) = std::sync::mpsc::channel();
    tokio::task::spawn_blocking(move || {
      let result = (|| {
        if Instant::now() >= deadline {
          if let Ok(mut slot) = slot.lock()
            && slot.commit == commit
            && slot.epoch == epoch
            && slot.client.is_none()
          {
            slot.cleanup_pending = false;
          }
          return Err("public MCP installation deadline elapsed before config write".into());
        }
        let installed = match runtime.block_on(await_public_deadline(
          deadline,
          "runtime config write",
          config.write_config(),
        )) {
          Ok(Ok(installed)) => installed,
          Ok(Err(error)) | Err(error) => {
            if let Ok(mut slot) = slot.lock()
              && slot.commit == commit
              && slot.epoch == epoch
              && slot.client.is_none()
            {
              slot.cleanup_pending = false;
            }
            return Err(error);
          }
        };
        let inputs = installed.supervisor_inputs();
        let result = PublicMcpSession::start(inputs, deadline);
        let mut slot = slot
          .lock()
          .map_err(|error| format!("Public MCP session slot lock poisoned: {error}"))?;
        let generation_matches = slot.commit == commit && slot.epoch == epoch;
        match result {
          Ok(client) => {
            slot.client = Some(PublicSessionProcess::Ready(client));
            slot.cleanup_pending = !generation_matches;
            if generation_matches {
              slot.skill_catalog = Some(skill_catalog);
              slot.bundle_catalog = Some(bundle_catalog);
              slot.rule_catalog = Some(rule_catalog);
              Ok(())
            } else {
              Err("public MCP generation changed during client startup".into())
            }
          }
          Err(error) => {
            let message = error.message().to_owned();
            slot.client = Some(PublicSessionProcess::Failed(error));
            slot.cleanup_pending = true;
            drop(slot);
            Err(message)
          }
        }
      })();
      deliver_public_start_result(result_sender, result, &ownership_receiver, slot);
    });
    let result = result_receiver
      .await
      .map_err(|error| format!("public MCP startup worker failed before reporting its outcome: {error}"))?;
    let _ = ownership_sender.send(());
    result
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
      agent: None,
      proposals: None,
    }
  }

  fn authorize_request(&self, method: &str, request: &Value, bound_commit: Option<&str>) -> StdResult<(), String> {
    // §8: an agent-authenticated request may only initialize, list
    // tools, ping, and call the proposal tools — even though the
    // underlying policy is the owner vault's. Read scopes for agents
    // over MCP arrive separately; until then the proposal-status
    // operations are the whole surface.
    if self.agent.is_some() {
      return Self::authorize_agent_request(method, request);
    }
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
          "skills_select" => Ok(()),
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

  /// §8 agent surface: proposal submission and status, plus reads
  /// (`bm_search`/`bm_read`) filtered to the agent's visibility
  /// allowlist at dispatch. No approval tool exists for agents in
  /// this build — deciding a proposal is the owner's CLI action,
  /// and no agent mode may merge (`AgentIdentity::may_merge` is
  /// deny-by-default).
  fn authorize_agent_request(method: &str, request: &Value) -> StdResult<(), String> {
    match method {
      "initialize" | "ping" | "tools/list" => Ok(()),
      "tools/call" => {
        let name = request
          .pointer("/params/name")
          .and_then(Value::as_str)
          .unwrap_or_default();
        if matches!(
          name,
          "propose_note" | "proposal_list" | "proposal_show" | "bm_search" | "bm_read"
        ) {
          Ok(())
        } else {
          Err("agent credentials may only call the proposal and read tools on this connection".to_owned())
        }
      }
      _ => Err("agent credentials may only call the proposal and read tools on this connection".to_owned()),
    }
  }

  fn tool_list(&self) -> Value {
    if self.agent.is_some() {
      return agent_tool_list();
    }
    if self.policy == BrokerPolicy::PublicOnly {
      return json!([{
        "name":"bm_read",
        "description":"Read manifest-verified source from the public generation. Exact reads are supported for snapshot-pinned public rules.",
        "inputSchema":{"type":"object","properties":{"identifier":{"type":"string"},"exact_source":{"type":"boolean"},"expected_snapshot_commit":{"type":"string"}},"required":["identifier"]},
        "annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true}
      }]);
    }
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
            matches!(name, Some("bm_read" | "skills_select"))
          }
        });
    }
    tools
  }
}

async fn wait_and_retire_public_session(
  slot: Arc<Mutex<PublicSessionSlot>>,
  deadline: Instant,
) -> StdResult<(), String> {
  let reserved = await_public_deadline(deadline, "in-flight public request or startup", async {
    loop {
      if Instant::now() >= deadline {
        return Err("public broker deadline elapsed during in-flight public request or startup".to_owned());
      }
      match slot.try_lock() {
        Ok(active) if active.retiring || (active.client.is_none() && active.cleanup_pending) => (),
        Ok(active) if active.client.is_none() => return Ok(false),
        Ok(mut active) => {
          active.cleanup_pending = true;
          active.retiring = true;
          return Ok(true);
        }
        Err(std::sync::TryLockError::WouldBlock) => (),
        Err(std::sync::TryLockError::Poisoned(_)) => return Err("public MCP session slot lock poisoned".to_owned()),
      }
      tokio::time::sleep(Duration::from_millis(10)).await;
    }
  })
  .await??;
  if !reserved {
    return Ok(());
  }

  let cleanup = tokio::task::spawn_blocking(move || {
    let mut active = slot
      .lock()
      .map_err(|error| format!("Public MCP session slot lock poisoned: {error}"))?;
    let result = match active.client.as_mut() {
      Some(PublicSessionProcess::Ready(client)) => client.stop_before(deadline),
      Some(PublicSessionProcess::Failed(error)) => error.stop_before(deadline),
      None => Err("Public MCP session disappeared during cleanup".into()),
    }
    .and_then(|outcome| finalize_public_session_cleanup(&mut active, &outcome));
    active.retiring = false;
    drop(active);
    result
  });
  match tokio::time::timeout_at(tokio::time::Instant::from_std(deadline), cleanup).await {
    Ok(Ok(result)) => result,
    Ok(Err(error)) => Err(format!("public MCP cleanup worker failed: {error}")),
    Err(_) => Err("public MCP cleanup deadline elapsed".into()),
  }
}

fn cleanup_abandoned_public_start(slot: Arc<Mutex<PublicSessionSlot>>) {
  loop {
    let Ok(mut active) = slot.lock() else { return };
    if active.retiring {
      drop(active);
      std::thread::sleep(Duration::from_millis(100));
      continue;
    }
    if active.client.is_none() {
      if !active.cleanup_pending {
        return;
      }
      // Startup ownership was never confirmed. Keep the slot retained and unavailable.
      drop(active);
      std::thread::sleep(Duration::from_millis(100));
      continue;
    }
    active.cleanup_pending = true;
    let deadline = Instant::now() + PUBLIC_SESSION_STOP_TIMEOUT;
    let outcome = match active.client.as_mut().expect("checked public session client") {
      PublicSessionProcess::Ready(client) => client.stop_before(deadline),
      PublicSessionProcess::Failed(error) => error.stop_before(deadline),
    };
    if let Ok(outcome) = outcome {
      if finalize_public_session_cleanup(&mut active, &outcome).is_err() {
        drop(active);
        // The owner caches a terminal unconfirmed outcome. Retain the lease for the
        // process lifetime so this endpoint cannot replace an unconfirmed child.
        std::mem::forget(slot);
      }
      return;
    }
    drop(active);
    std::thread::sleep(Duration::from_millis(100));
  }
}

fn deliver_public_start_result(
  result_sender: tokio::sync::oneshot::Sender<StdResult<(), String>>,
  result: StdResult<(), String>,
  ownership_receiver: &std::sync::mpsc::Receiver<()>,
  slot: Arc<Mutex<PublicSessionSlot>>,
) {
  if result_sender.send(result).is_err() || ownership_receiver.recv().is_err() {
    // Keep an unconfirmed process owner alive without preventing Tokio's blocking pool from shutting down.
    std::thread::spawn(move || cleanup_abandoned_public_start(slot));
  }
}

fn finalize_public_session_cleanup(
  slot: &mut PublicSessionSlot,
  outcome: &SupervisorCleanupOutcome,
) -> StdResult<(), String> {
  match outcome.reap_status {
    ReapStatus::NoChild | ReapStatus::Reaped => {
      slot.client.take();
      slot.cleanup_pending = false;
      Ok(())
    }
    ReapStatus::Unconfirmed => Err(format!(
      "public MCP session cleanup could not confirm workload teardown{}",
      outcome
        .diagnostics
        .as_deref()
        .map_or_else(String::new, |diagnostics| format!(": {diagnostics}"))
    )),
  }
}

fn public_only_route_denial(method: &str, request: &Value) -> Option<&'static str> {
  match method {
    "skills/get" | "resources/read"
      if request
        .pointer("/params/uri")
        .and_then(Value::as_str)
        .is_some_and(|uri| uri.starts_with("owner-skill://")) =>
    {
      Some("owner skill bundle resources are available only through the owner vault connection")
    }
    "tools/call"
      if matches!(
        request.pointer("/params/name").and_then(Value::as_str),
        Some("owner_skills_select" | "owner_skill_bundles_select")
      ) =>
    {
      Some("owner skill access is available only through the owner vault connection")
    }
    "tools/call"
      if request.pointer("/params/name").and_then(Value::as_str) == Some("bm_read")
        && request
          .pointer("/params/arguments/exact_source")
          .and_then(Value::as_bool)
          == Some(true)
        && !request
          .pointer("/params/arguments/identifier")
          .and_then(Value::as_str)
          .is_some_and(|path| {
            (path.starts_with("public/rules/") && path.len() > "public/rules/".len())
              || (path.starts_with("public/skills/") && path.len() > "public/skills/".len())
          }) =>
    {
      Some("public exact skill reads are unavailable until the selector runtime is bound")
    }
    _ => None,
  }
}

fn owner_tool_list() -> Value {
  json!([
    {"name":"bm_search","description":format!("Search the read-only {} vault.", configuration::APP_NAME),"inputSchema":{"type":"object","properties":{"query":{"type":"string"}},"required":["query"]},"annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true}},
    {"name":"bm_read","description":format!("Read an entry from the read-only {} vault. Set exact_source=true to return original Markdown bytes from the active archive snapshot, with its commit and SHA-256.", configuration::APP_NAME),"inputSchema":{"type":"object","properties":{"identifier":{"type":"string"},"exact_source":{"type":"boolean","description":"Return exact UTF-8 source from the active archived snapshot for supported rule and selected skill paths."},"expected_snapshot_commit":{"type":"string","description":"Reject the read if the active snapshot differs from the commit returned by a selection tool."}},"required":["identifier"]},"annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true}},
    {"name":"rules_select","description":"Select scoped rule summaries from the active read-only vault snapshot. Full rule text is read separately with bm_read exact_source=true and expected_snapshot_commit.","inputSchema":{"type":"object","properties":{"project":{"type":"string","description":"Explicit stable project slug from trusted task/workspace context; never inferred from paths."},"language":{"type":"string"},"path":{"type":"string","description":"Project-relative POSIX source path."},"task":{"type":"string"}},"required":["project"]},"annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true}},
    {"name":"skills_select","description":"List active public standalone skill summaries, optionally matching an exact skill ID and version, from the active read-only vault snapshot. Read a returned path with bm_read exact_source=true and expected_snapshot_commit.","inputSchema":{"type":"object","properties":{"id":{"type":"string","maxLength":256,"pattern":"^skill-[a-z0-9]+(-[a-z0-9]+)*$"},"version":{"type":"string","maxLength":256,"pattern":"^[1-9][0-9]*$","description":"Exact skill version to select (requires id)"},"area":{"type":"string","enum":["skills","rules","memory"],"description":"Vault area subdirectory to select from (skills, rules, or memory)"}},"additionalProperties":false},"annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true}},
    {"name":"owner_skills_select","description":"List active internal or private standalone skill summaries from the owner vault snapshot. Choose one visibility level and read a returned path with bm_read exact_source=true and expected_snapshot_commit.","inputSchema":{"type":"object","properties":{"visibility":{"type":"string","enum":["internal","private"]},"id":{"type":"string","maxLength":256,"pattern":"^skill-[a-z0-9]+(-[a-z0-9]+)*$"},"version":{"type":"string","maxLength":256,"pattern":"^[1-9][0-9]*$","description":"Exact skill version to select (requires id)"},"area":{"type":"string","enum":["skills","rules","memory"],"description":"Vault area subdirectory to select from (skills, rules, or memory)"}},"required":["visibility"],"additionalProperties":false},"annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true}},
    {"name":"owner_skill_bundles_select","description":"Select active internal or private skill bundle manifests from the owner vault snapshot. Choose one visibility level; read listed resources only through resources/read with the returned owner-skill URI.","inputSchema":{"type":"object","properties":{"visibility":{"type":"string","enum":["internal","private"]},"id":{"type":"string","maxLength":256,"pattern":"^skill-[a-z0-9]+(-[a-z0-9]+)*$"}},"required":["visibility"],"additionalProperties":false},"annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true}}
  ])
}

/// §8: the tools an agent-authenticated connection sees: proposal
/// submission and status, plus the read tools (filtered to the
/// agent's visibility allowlist at dispatch). There is deliberately
/// no approve, reject, or generic write tool for agents to call.
fn agent_tool_list() -> Value {
  let mut tools = proposal_tool_list();
  let owner_tools = owner_tool_list();
  for read_tool in ["bm_search", "bm_read"] {
    if let Some(tool) = owner_tools
      .as_array()
      .and_then(|tools| {
        tools
          .iter()
          .find(|tool| tool.get("name").and_then(Value::as_str) == Some(read_tool))
      })
      .cloned()
    {
      tools.as_array_mut().expect("proposal tool list is an array").push(tool);
    }
  }
  tools
}

fn proposal_tool_list() -> Value {
  json!([
    {"name":"propose_note","description":"Submit a proposal to create or edit one vault entry. The change is prepared and validated in an isolated worktree and does not touch the canonical vault until the owner approves it. Returns the proposal record.","inputSchema":{"type":"object","properties":{"target_path":{"type":"string","description":"Vault-relative target such as internal/memory/facts/example.md (<visibility>/<area>/.../*.md)."},"content":{"type":"string","description":"Complete proposed file contents, including frontmatter whose visibility matches the target directory."},"idempotency_key":{"type":"string","description":"Optional: retrying with the same key returns the first proposal instead of creating a duplicate."},"session_label":{"type":"string","description":"Optional session label recorded on the proposal."},"task_label":{"type":"string","description":"Optional task label recorded on the proposal."}},"required":["target_path","content"],"additionalProperties":false},"annotations":{"readOnlyHint":false,"destructiveHint":false,"idempotentHint":false}},
    {"name":"proposal_list","description":"List your own proposals, optionally filtered by status.","inputSchema":{"type":"object","properties":{"status":{"type":"string","enum":["pending","approved","rejected","expired"],"description":"Optional lifecycle status filter."}},"additionalProperties":false},"annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true}},
    {"name":"proposal_show","description":"Show one of your proposals by id: its record plus, while it is pending, the diff approval would land.","inputSchema":{"type":"object","properties":{"id":{"type":"string","description":"The proposal id returned by propose_note."}},"required":["id"],"additionalProperties":false},"annotations":{"readOnlyHint":true,"destructiveHint":false,"idempotentHint":true}}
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
    let launcher = read_to_string(pointer)
      .map_err(|error| format!("Vault Search is still preparing its read-only index: {error}"))?;
    let launcher = PathBuf::from(launcher);
    if !launcher.is_absolute() {
      return Err("The active read-only vault launcher path is invalid.".into());
    }
    Ok(launcher)
  }
}

impl ResolvedSnapshot {
  fn from_pointer(pointer: &Path, source_error: &str) -> StdResult<Self, String> {
    let pointer_metadata = fs::symlink_metadata(pointer)
      .map_err(|error| format!("Vault Search is still preparing its read-only index: {error}"))?;
    if pointer_metadata.file_type().is_symlink() || !pointer_metadata.is_file() {
      return Err("The active read-only vault pointer is invalid.".into());
    }
    let launcher = PathBuf::from(
      read_to_string(pointer)
        .map_err(|error| format!("Vault Search is still preparing its read-only index: {error}"))?,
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
      let metadata = fs::symlink_metadata(&path).map_err(|error| format!("{source_error}: {error}"))?;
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
  #[cfg(target_os = "linux")]
  openbot: Option<OpenBotListener>,
}

#[cfg(target_os = "linux")]
struct OpenBotListener {
  task: tokio::task::JoinHandle<()>,
  socket: PathBuf,
  client: PathBuf,
}

/// Explicit inputs for starting a separate public-only MCP endpoint.
///
/// Paths and the selected Git commit are operator supplied. This configuration does not prove
/// authenticated provenance, protect mutable state from the same user, or establish host isolation.
pub struct PublicMcpBrokerConfig {
  /// Private directory dedicated to this public broker socket and lock.
  pub broker_state_dir: PathBuf,
  /// Git repository, full commit, vault subtree, source tree, mirror, and manifest to verify.
  pub archive: super::public_generation::PublicArchiveSpec,
  /// Explicit pinned verifier resource root, Git executable, home, and timeout.
  pub verifier: super::public_generation::PublicVerifierRuntime,
  /// Explicit pinned serving runtime and fresh configuration path.
  pub serving: super::public_session_config::PublicServingRuntimePaths,
  /// Deadline for archive verification, preparation, installation, and startup.
  pub deadline: Instant,
}

/// A separate public-only MCP broker and its dedicated Basic Memory process.
pub struct PublicMcpBroker {
  task: tokio::task::JoinHandle<StdResult<(), String>>,
  task_complete: bool,
  task_error: Option<String>,
  shutdown: Option<tokio::sync::oneshot::Sender<()>>,
  access: BrokerAccess,
  socket: PathBuf,
  client: PathBuf,
  _state_lock: Arc<File>,
  stopped: bool,
}

/// Startup failure that retains any public process owner created during the attempt.
pub struct PublicMcpBrokerStartError {
  message: String,
  // Boxed: the access grew with the §8 agent fields, and the startup
  // error must stay small enough to return by value.
  access: Option<Box<BrokerAccess>>,
}

impl PublicMcpBrokerStartError {
  const fn before_launch(message: String) -> Self {
    Self { message, access: None }
  }

  fn with_owner(message: String, access: BrokerAccess) -> Self {
    Self {
      message,
      access: Some(Box::new(access)),
    }
  }

  /// Returns the startup diagnostic.
  #[must_use]
  pub fn message(&self) -> &str {
    &self.message
  }

  /// Waits for any retained public session process to stop before replacement.
  ///
  /// # Errors
  /// Returns an error if process cleanup is not confirmed before `deadline`.
  pub async fn stop_before(&mut self, deadline: Instant) -> StdResult<(), String> {
    let Some(access) = self.access.as_ref() else {
      return Ok(());
    };
    let generation = access
      .public_generation
      .as_ref()
      .ok_or_else(|| "public startup failure lost its generation binding".to_owned())?;
    let slot = Arc::clone(
      &await_public_deadline(deadline, "public generation lock", generation.lock())
        .await?
        .session,
    );
    wait_and_retire_public_session(slot, deadline).await?;
    self.access = None;
    Ok(())
  }
}

impl core::fmt::Debug for PublicMcpBrokerStartError {
  fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    formatter
      .debug_tuple("PublicMcpBrokerStartError")
      .field(&self.message)
      .finish()
  }
}

impl core::fmt::Display for PublicMcpBrokerStartError {
  fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
    formatter.write_str(&self.message)
  }
}

impl std::error::Error for PublicMcpBrokerStartError {}

impl Drop for PublicMcpBrokerStartError {
  fn drop(&mut self) {
    if let Some(access) = self.access.as_ref() {
      request_public_session_stop(access);
    }
  }
}

impl From<String> for PublicMcpBrokerStartError {
  fn from(message: String) -> Self {
    Self::before_launch(message)
  }
}

async fn await_public_deadline<F>(deadline: Instant, stage: &str, future: F) -> StdResult<F::Output, String>
where
  F: std::future::Future,
{
  tokio::time::timeout_at(tokio::time::Instant::from_std(deadline), future)
    .await
    .map_err(|error| format!("public broker deadline elapsed during {stage}: {error}"))
}

async fn verify_public_broker_archive(
  spec: super::public_generation::PublicArchiveSpec,
  runtime: super::public_generation::PublicVerifierRuntime,
  deadline: Instant,
) -> StdResult<(super::public_generation::VerifiedPublicArchive, SnapshotContext), String> {
  let archive = await_public_deadline(
    deadline,
    "archive verification",
    super::public_generation::VerifiedPublicArchive::verify(spec, runtime),
  )
  .await?
  .map_err(|error| format!("verify explicit public archive: {error}"))?;
  let generation_dir = archive
    .source_root()
    .parent()
    .and_then(Path::parent)
    .ok_or_else(|| "verified public source has no generation directory".to_owned())?;
  let generation_state = generation_dir
    .parent()
    .ok_or_else(|| "verified public generation has no state directory".to_owned())?;
  let resolved = ResolvedSnapshot::from_generation(
    generation_state,
    &generation_dir.join("serve-mcp.sh"),
    "The verified public generation has no source tree.",
  )?;
  if resolved.commit != archive.commit() || resolved.source_root != archive.source_root() {
    return Err("verified public archive and explicit snapshot do not describe one generation".into());
  }
  let snapshot = SnapshotContext {
    launcher_pointer: None,
    explicit_snapshot: Some(resolved),
  };
  Ok((archive, snapshot))
}

async fn prepare_public_broker_session(
  archive: &super::public_generation::VerifiedPublicArchive,
  paths: super::public_session_config::PublicServingRuntimePaths,
  deadline: Instant,
) -> StdResult<super::public_session_config::BoundPublicSessionConfig, String> {
  let serving = super::public_session_config::PublicServingRuntime::explicit(paths)?;
  let prepared = await_public_deadline(
    deadline,
    "Basic Memory preparation",
    super::public_session_prepare::prepare(archive, &serving, deadline),
  )
  .await??;
  await_public_deadline(
    deadline,
    "runtime configuration binding",
    super::public_session_config::BoundPublicSessionConfig::bind(archive, serving, prepared),
  )
  .await?
}

impl PublicMcpBroker {
  /// Verifies, prepares, installs, and starts an explicitly configured public-only MCP endpoint.
  ///
  /// The endpoint uses a fresh, dedicated Basic Memory state directory and serves only an explicitly
  /// verified generation. Any preparation, handshake, or endpoint setup failure
  /// returns an error. The archive and runtime paths remain point-in-time local consistency inputs.
  ///
  /// # Errors
  /// Returns an error if paths are malformed, archive verification or index preparation fails, the
  /// dedicated MCP session cannot initialize, or the broker endpoint cannot be secured.
  ///
  /// # Panics
  /// Panics if a newly constructed public broker access has no generation binding.
  pub async fn start(config: PublicMcpBrokerConfig) -> StdResult<Self, PublicMcpBrokerStartError> {
    validate_public_broker_state_separation(&config)?;
    let state_lock = acquire_public_broker_lock(&config.broker_state_dir)?;
    let (archive, snapshot) = verify_public_broker_archive(config.archive, config.verifier, config.deadline).await?;
    let resource_root = archive.resource_root().to_path_buf();
    let bound = prepare_public_broker_session(&archive, config.serving, config.deadline).await?;
    let access = BrokerAccess::public_only(archive, snapshot)?;
    {
      let generation = access
        .public_generation
        .as_ref()
        .expect("new public generation")
        .lock()
        .await;
      generation
        .session
        .lock()
        .map_err(|error| format!("public session slot lock poisoned: {error}"))?
        .state_lock = Some(Arc::clone(&state_lock));
    }
    match await_public_deadline(
      config.deadline,
      "public MCP installation and handshake",
      access.install_prepared_public_session(bound, config.deadline),
    )
    .await
    {
      Ok(Ok(())) => (),
      Ok(Err(error)) | Err(error) => return Err(PublicMcpBrokerStartError::with_owner(error, access)),
    }
    if Instant::now() >= config.deadline {
      return Err(PublicMcpBrokerStartError::with_owner(
        "public broker deadline elapsed before endpoint publication".into(),
        access,
      ));
    }

    let (listener, socket, client, state_lock, selector, skills_selector, project_map) =
      match prepare_public_listener(&config.broker_state_dir, &resource_root, state_lock) {
        Ok(listener) => listener,
        Err(error) => return Err(PublicMcpBrokerStartError::with_owner(error, access)),
      };
    let (shutdown, receiver) = tokio::sync::oneshot::channel();
    let task_access = access.clone();
    let task_lock = Arc::clone(&state_lock);
    let task = tokio::spawn(async move {
      run_public(
        listener,
        task_access,
        selector,
        skills_selector,
        project_map,
        receiver,
        task_lock,
      )
      .await
    });
    let broker = Self {
      task,
      task_complete: false,
      task_error: None,
      shutdown: Some(shutdown),
      access,
      socket,
      client,
      _state_lock: state_lock,
      stopped: false,
    };
    Ok(broker)
  }

  /// Returns the executable stdio client launcher for this public-only endpoint.
  #[must_use]
  pub fn client_path(&self) -> &Path {
    &self.client
  }

  /// Replaces the public session with an explicitly selected generation on the existing endpoint.
  ///
  /// The broker stops serving requests during replacement and keeps the original endpoint lease.
  /// Use the same broker state directory, Git repository, vault subtree, and helper resource root,
  /// an empty dedicated Basic Memory state directory, and an unused runtime config path.
  ///
  /// # Errors
  /// Returns an error if candidate verification, teardown, preparation, or handshake fails before
  /// the deadline. Once teardown begins, the endpoint remains unavailable until a replacement
  /// successfully starts. Retry with fresh preparation paths if the previous attempt used them.
  pub async fn refresh(&mut self, config: PublicMcpBrokerConfig) -> StdResult<(), String> {
    self.replace_session(config, false).await
  }

  /// Reconnects the existing endpoint to the selected public Git commit using a fresh index and session.
  ///
  /// Takes the same explicit configuration and follows the same teardown as [`Self::refresh`], with
  /// the additional requirement that the candidate pins the currently selected commit.
  ///
  /// # Errors
  /// Returns an error if the commit differs, the previous session cannot be reaped, or fresh
  /// preparation and startup fail before the deadline.
  pub async fn reconnect(&mut self, config: PublicMcpBrokerConfig) -> StdResult<(), String> {
    self.replace_session(config, true).await
  }

  async fn replace_session(&mut self, config: PublicMcpBrokerConfig, same_commit: bool) -> StdResult<(), String> {
    if self.stopped || self.shutdown.is_none() || self.task.is_finished() {
      return Err("public broker endpoint is stopped".into());
    }
    validate_public_broker_state_separation(&config)?;
    let broker_state = self
      .client
      .parent()
      .ok_or_else(|| "public endpoint has no state directory".to_owned())?;
    if canonicalize_broker_state_path(&config.broker_state_dir)? != canonicalize_broker_state_path(broker_state)? {
      return Err("public replacement requires the existing broker state directory".into());
    }
    let mut state = fs::read_dir(&config.serving.state_root)
      .map_err(|error| format!("inspect fresh public Basic Memory state: {error}"))?;
    if state.next().is_some() {
      return Err("public replacement requires an empty Basic Memory state directory".into());
    }
    match fs::symlink_metadata(&config.serving.config_path) {
      Ok(_) => return Err("public replacement requires an unused runtime config path".into()),
      Err(error) if error.kind() == ErrorKind::NotFound => (),
      Err(error) => return Err(format!("inspect fresh public runtime config path: {error}")),
    }
    let deadline = config.deadline;
    let (archive, snapshot) = verify_public_broker_archive(config.archive, config.verifier, deadline).await?;
    self
      .access
      .suspend_public_session(&archive, &snapshot, same_commit, deadline)
      .await?;
    let bound = prepare_public_broker_session(&archive, config.serving, deadline).await?;
    self.access = self.access.replace_public_binding(archive, snapshot, deadline).await?;
    await_public_deadline(
      deadline,
      "public MCP replacement handshake",
      self.access.install_prepared_public_session(bound, deadline),
    )
    .await??;
    let generation = self
      .access
      .public_generation
      .as_ref()
      .expect("public generation binding");
    let mut active = await_public_deadline(deadline, "public replacement publication", generation.lock()).await?;
    if Instant::now() >= deadline {
      return Err("public broker deadline elapsed before replacement publication".into());
    }
    if self.task.is_finished() {
      return Err("public broker endpoint stopped during replacement".into());
    }
    active.accepting = true;
    drop(active);
    Ok(())
  }

  /// Waits for the broker accept task to exit without stopping its session.
  ///
  /// The caller must still call [`Self::shutdown`] to retire the dedicated session.
  /// Waiting is cancellation-safe: cancelling this future does not cancel the task.
  ///
  /// # Errors
  /// Returns the accept task's failure, including a panic or cancellation.
  pub async fn wait_for_exit(&mut self) -> StdResult<(), String> {
    if !self.task_complete {
      self.task_error = match (&mut self.task).await {
        Ok(result) => result.err(),
        Err(error) => Some(format!("public broker task failed: {error}")),
      };
      self.task_complete = true;
    }
    self.task_error.as_ref().map_or(Ok(()), |error| Err(error.clone()))
  }

  /// Stops accepting requests and waits for the dedicated public process to be reaped.
  ///
  /// A timeout or unconfirmed cleanup preserves the broker and child owner, so the method may be
  /// called again with a later deadline. After confirmed shutdown, drop this handle to release
  /// the endpoint lease before starting another broker in the same state directory.
  ///
  /// # Errors
  /// Returns an error if broker shutdown or public child cleanup is not confirmed before `deadline`.
  pub async fn shutdown(&mut self, deadline: Instant) -> StdResult<(), String> {
    if !self.stopped {
      if !self.task_complete {
        if let Some(shutdown) = self.shutdown.take() {
          let _ = shutdown.send(());
        }
        self.task_error = match tokio::time::timeout_at(tokio::time::Instant::from_std(deadline), &mut self.task).await
        {
          Ok(Ok(result)) => result.err(),
          Ok(Err(error)) => Some(format!("public broker task failed: {error}")),
          Err(_) => return Err("public broker did not stop before shutdown deadline".into()),
        };
        self.task_complete = true;
      }
      let generation = self
        .access
        .public_generation
        .as_ref()
        .ok_or_else(|| "public broker lost its generation binding".to_owned())?;
      let slot = Arc::clone(
        &await_public_deadline(deadline, "public generation lock", generation.lock())
          .await?
          .session,
      );
      wait_and_retire_public_session(slot, deadline).await?;
      match fs::symlink_metadata(&self.socket) {
        Ok(metadata) if metadata.file_type().is_socket() => {
          fs::remove_file(&self.socket).map_err(|error| format!("remove public MCP socket: {error}"))?;
        }
        Ok(_) => return Err("public MCP socket path was replaced by a non-socket".into()),
        Err(error) if error.kind() == ErrorKind::NotFound => (),
        Err(error) => return Err(format!("inspect public MCP socket before removal: {error}")),
      }
      self.stopped = true;
      if let Some(error) = self.task_error.as_ref() {
        return Err(error.clone());
      }
    }
    Ok(())
  }
}

impl Drop for PublicMcpBroker {
  fn drop(&mut self) {
    if let Some(shutdown) = self.shutdown.take() {
      let _ = shutdown.send(());
    }
    if !self.stopped {
      request_public_session_stop(&self.access);
    }
  }
}

fn validate_public_broker_state_separation(config: &PublicMcpBrokerConfig) -> StdResult<(), String> {
  let broker_state = canonicalize_broker_state_path(&config.broker_state_dir)?;
  let serving = &config.serving;
  let inputs = [
    ("repository", config.archive.repository_root()),
    ("public source", config.archive.source_root()),
    ("public mirror", config.archive.mirror_root()),
    ("public manifest", config.archive.manifest_path()),
    ("verifier resource root", config.verifier.resource_root()),
    ("Git executable", config.verifier.git_executable()),
    ("verifier home", config.verifier.home()),
    ("serving resource root", serving.resource_root.as_path()),
    ("serving Python", serving.runtime_python.as_path()),
    ("unshare executable", serving.unshare.as_path()),
    ("Bubblewrap executable", serving.bubblewrap.as_path()),
    ("Basic Memory executable", serving.basic_memory.as_path()),
    ("model cache", serving.model_cache.as_path()),
    ("mount executable", serving.mount_executable.as_path()),
    ("unmount executable", serving.umount_executable.as_path()),
    ("closure manifest", serving.closure_manifest.as_path()),
    ("serving public mirror", serving.public_mirror.as_path()),
    ("dedicated Basic Memory state", serving.state_root.as_path()),
    ("runtime config", serving.config_path.as_path()),
  ];
  for (label, path) in inputs {
    let canonical = canonicalize_with_missing_tail(path)?;
    if broker_state.starts_with(&canonical) || canonical.starts_with(&broker_state) {
      return Err(format!("public broker state directory overlaps the configured {label}"));
    }
  }
  Ok(())
}

fn canonicalize_broker_state_path(path: &Path) -> StdResult<PathBuf, String> {
  if fs::symlink_metadata(path).is_ok_and(|metadata| metadata.file_type().is_symlink()) {
    return Err("public broker state directory must not be a symlink".into());
  }
  canonicalize_with_missing_tail(path)
}

fn canonicalize_with_missing_tail(path: &Path) -> StdResult<PathBuf, String> {
  if !path.is_absolute() {
    return Err("operator paths used for public broker separation must be absolute".into());
  }
  let mut cursor = path.to_path_buf();
  let mut tail = Vec::new();
  loop {
    match fs::symlink_metadata(&cursor) {
      Ok(_) => {
        let mut resolved = cursor
          .canonicalize()
          .map_err(|error| format!("resolve operator path for public broker separation: {error}"))?;
        if !tail.is_empty() && !fs::metadata(&resolved).is_ok_and(|resolved_metadata| resolved_metadata.is_dir()) {
          return Err("public broker state path has a non-directory parent".into());
        }
        for component in tail.iter().rev() {
          resolved.push(component);
        }
        return Ok(resolved);
      }
      Err(error) if error.kind() == ErrorKind::NotFound => {
        let component = cursor
          .file_name()
          .ok_or_else(|| "operator path has no existing ancestor".to_owned())?;
        tail.push(component.to_os_string());
        if !cursor.pop() {
          return Err("operator path has no existing ancestor".into());
        }
      }
      Err(error) => return Err(format!("inspect operator path for public broker separation: {error}")),
    }
  }
}

fn acquire_public_broker_lock(state_dir: &Path) -> StdResult<Arc<File>, String> {
  if !state_dir.is_absolute() {
    return Err("public broker state directory must be absolute".into());
  }
  fs::create_dir_all(state_dir).map_err(|error| format!("create public broker state directory: {error}"))?;
  let metadata =
    fs::symlink_metadata(state_dir).map_err(|error| format!("inspect public broker state directory: {error}"))?;
  if metadata.file_type().is_symlink() || !metadata.is_dir() || metadata.uid() != geteuid().as_raw() {
    return Err("public broker state directory must be an owner-controlled real directory".into());
  }
  fs::set_permissions(state_dir, Permissions::from_mode(0o700))
    .map_err(|error| format!("secure public broker state directory: {error}"))?;
  let lock_path = state_dir.join("public-broker.lock");
  let lock = OpenOptions::new()
    .read(true)
    .write(true)
    .create(true)
    .truncate(false)
    .mode(0o600)
    .custom_flags(OFlags::NOFOLLOW.bits().cast_signed())
    .open(&lock_path)
    .map_err(|error| format!("open public broker lock: {error}"))?;
  let lock_metadata = lock
    .metadata()
    .map_err(|error| format!("inspect public broker lock: {error}"))?;
  if !lock_metadata.is_file() || lock_metadata.uid() != geteuid().as_raw() {
    return Err("public broker lock must be a caller-owned regular file".into());
  }
  lock
    .try_lock()
    .map_err(|error| format!("public broker state is already in use: {error}"))?;
  Ok(Arc::new(lock))
}

fn prepare_public_listener(
  state_dir: &Path,
  resource_root: &Path,
  state_lock: Arc<File>,
) -> StdResult<PreparedPublicListener, String> {
  let socket = public_socket_path(state_dir)?;
  remove_stale_socket(&socket)?;
  let listener = UnixListener::bind(&socket).map_err(|error| format!("bind public MCP socket: {error}"))?;
  set_permissions(&socket, Permissions::from_mode(0o600))
    .map_err(|error| format!("secure public MCP socket: {error}"))?;
  let client = state_dir.join("public-mcp-client");
  write_client(&client, &socket)?;
  let root = resource_root
    .canonicalize()
    .map_err(|error| format!("resolve public resource root: {error}"))?;
  let selector = None;
  // Skill selection runs in-process; no trusted selector resource is pinned.
  let skills_selector = None;
  let project_map = trusted_resource(&root, "build/rule-projects.json");
  Ok((
    listener,
    socket,
    client,
    state_lock,
    selector,
    skills_selector,
    project_map,
  ))
}

impl Broker {
  #[cfg(target_os = "linux")]
  pub(super) fn openbot_client(&self) -> Option<&Path> {
    self.openbot.as_ref().map(|listener| listener.client.as_path())
  }

  pub(super) fn start(
    state_dir: &Path,
    root: &Path,
    session: Arc<Mutex<SessionSlot>>,
    tokens: Option<api::tokens::TokenStore>,
    agents: Option<api::agents::AgentStore>,
    proposals: Option<ProposalService>,
  ) -> StdResult<(Self, PathBuf), String> {
    let root = root
      .canonicalize()
      .map_err(|error| format!("could not resolve selector resource root: {error}"))?;
    let selector = None;
    // Skill selection runs in-process; no trusted selector resource is pinned.
    let skills_selector = None;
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
    #[cfg(target_os = "linux")]
    let openbot = start_openbot_listener(
      state_dir,
      &socket,
      Arc::clone(&session),
      launcher_pointer.clone(),
      (selector.clone(), skills_selector.clone(), project_map.clone()),
      super::openbot_grant::account_uid,
    )
    .map_err(|error| eprintln!("Could not start the OpenBot vault connection: {error}"))
    .ok();
    let mut access = BrokerAccess::owner_vault(session);
    access.proposals = proposals;
    let task = tokio::spawn(run(
      listener,
      access,
      launcher_pointer,
      selector,
      skills_selector,
      project_map,
      tokens,
      agents,
    ));
    Ok((
      Self {
        task,
        socket,
        #[cfg(target_os = "linux")]
        openbot,
      },
      client,
    ))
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
  broker_socket_path(state_dir, false)
}

fn broker_socket_path(state_dir: &Path, public: bool) -> StdResult<PathBuf, String> {
  let mut hasher = Sha256::new();
  if public {
    hasher.update(configuration::APP_SLUG.as_bytes());
    hasher.update(b"-public-broker\0");
  }
  hasher.update(state_dir.as_os_str().as_encoded_bytes());
  let digest = hasher.finalize();
  let mut identity = String::with_capacity(24);
  for byte in &digest[..12] {
    write!(&mut identity, "{byte:02x}").expect("writing to a string cannot fail");
  }
  // Keep this outside the app's per-process runtime directory. Existing stdio
  // clients retain this path after the app exits and use it to find the next
  // broker instance on restart.
  let directory = Path::new("/tmp").join(format!(
    "{}-mcp-{}-{identity}",
    configuration::APP_SLUG,
    geteuid().as_raw()
  ));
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

fn public_socket_path(state_dir: &Path) -> StdResult<PathBuf, String> {
  broker_socket_path(state_dir, true)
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

#[cfg(target_os = "linux")]
impl Drop for OpenBotListener {
  fn drop(&mut self) {
    self.task.abort();
    let _ = fs::remove_file(&self.socket);
    let _ = fs::remove_file(&self.client);
    if let Some(directory) = self.socket.parent() {
      let _ = fs::remove_dir(directory);
    }
  }
}

#[cfg(target_os = "linux")]
fn start_openbot_listener(
  state_dir: &Path,
  owner_socket: &Path,
  session: Arc<Mutex<SessionSlot>>,
  launcher: PathBuf,
  resources: (Option<PathBuf>, Option<PathBuf>, Option<PathBuf>),
  account_uid: fn() -> Result<u32>,
) -> StdResult<OpenBotListener, String> {
  let (selector, skills_selector, project_map) = resources;
  let owner_dir = owner_socket
    .parent()
    .ok_or_else(|| "owner socket has no parent".to_owned())?;
  let mut name = owner_dir.as_os_str().to_os_string();
  name.push("-openbot");
  let directory = PathBuf::from(name);
  match fs::symlink_metadata(&directory) {
    Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() && metadata.uid() == geteuid().as_raw() => {
    }
    Ok(_) => return Err("OpenBot socket directory is not owner-controlled".into()),
    Err(error) if error.kind() == ErrorKind::NotFound => {
      fs::create_dir(&directory).map_err(|error| format!("could not create OpenBot socket directory: {error}"))?;
    }
    Err(error) => return Err(format!("could not inspect OpenBot socket directory: {error}")),
  }
  set_permissions(&directory, Permissions::from_mode(0o711))
    .map_err(|error| format!("could not secure OpenBot socket directory: {error}"))?;
  let socket = directory.join("broker.sock");
  let client = directory.join("mcp-client");
  remove_stale_socket(&socket)?;
  let listener = UnixListener::bind(&socket).map_err(|error| format!("could not bind OpenBot socket: {error}"))?;
  set_permissions(&socket, Permissions::from_mode(0o666))
    .map_err(|error| format!("could not set OpenBot socket permissions: {error}"))?;
  write_client(&client, &socket)?;
  set_permissions(&client, Permissions::from_mode(0o755))
    .map_err(|error| format!("could not set OpenBot launcher permissions: {error}"))?;
  let state_dir = state_dir.to_path_buf();
  let task = tokio::spawn(async move {
    loop {
      let Ok((stream, _)) = listener.accept().await else {
        break;
      };
      let authorized = stream.peer_cred().is_ok_and(|peer| {
        super::openbot_grant::granted_uid(&state_dir) == Some(peer.uid()) && account_uid().ok() == Some(peer.uid())
      });
      if !authorized {
        continue;
      }
      let access = BrokerAccess::owner_vault(Arc::clone(&session));
      let launcher = launcher.clone();
      let selector = selector.clone();
      let skills_selector = skills_selector.clone();
      let project_map = project_map.clone();
      // OpenBot authenticates by peer credential (uid), not by token.
      tokio::spawn(async move {
        let _ = handle(
          stream,
          access,
          launcher,
          selector,
          skills_selector,
          project_map,
          None,
          None,
        )
        .await;
      });
    }
  });
  Ok(OpenBotListener { task, socket, client })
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
  let interpreter =
    relay_interpreter().map_err(|error| format!("could not resolve the MCP relay interpreter: {error}"))?;
  let source =
    launcher_bytes(&interpreter, socket).map_err(|error| format!("could not encode MCP client launcher: {error}"))?;
  let mut file = OpenOptions::new()
    .write(true)
    .create_new(true)
    .mode(0o700)
    .open(&temporary)
    .map_err(|error| format!("could not create MCP client launcher: {error}"))?;
  file
    .write_all(&source)
    .map_err(|error| format!("could not write MCP client launcher: {error}"))?;
  drop(file);
  fs::rename(&temporary, client).map_err(|error| format!("could not activate MCP client launcher: {error}"))
}

#[expect(
  clippy::too_many_arguments,
  reason = "The accept loop mirrors the per-connection context handle() builds"
)]
async fn run(
  listener: UnixListener,
  access: BrokerAccess,
  launcher: PathBuf,
  selector: Option<PathBuf>,
  skills_selector: Option<PathBuf>,
  project_map: Option<PathBuf>,
  tokens: Option<api::tokens::TokenStore>,
  agents: Option<api::agents::AgentStore>,
) {
  loop {
    match listener.accept().await {
      Ok((stream, _)) => {
        let access = access.clone();
        let launcher = launcher.clone();
        let selector = selector.clone();
        let skills_selector = skills_selector.clone();
        let project_map = project_map.clone();
        let tokens = tokens.clone();
        let agents = agents.clone();
        tokio::spawn(async move {
          let _ = handle(
            stream,
            access,
            launcher,
            selector,
            skills_selector,
            project_map,
            tokens,
            agents,
          )
          .await;
        });
      }
      Err(error) => eprintln!("MCP broker accept failed: {error}"),
    }
  }
}

async fn run_public(
  listener: UnixListener,
  access: BrokerAccess,
  selector: Option<PathBuf>,
  skills_selector: Option<PathBuf>,
  project_map: Option<PathBuf>,
  mut shutdown: tokio::sync::oneshot::Receiver<()>,
  _state_lock: Arc<File>,
) -> StdResult<(), String> {
  let mut connections = tokio::task::JoinSet::new();
  let result = loop {
    tokio::select! {
      _ = &mut shutdown => break Ok(()),
      accepted = listener.accept(), if public_connection_capacity(connections.len()) => match accepted {
        Ok((stream, _)) => {
          let access = access.clone();
          let selector = selector.clone();
          let skills_selector = skills_selector.clone();
          let project_map = project_map.clone();
          connections.spawn(async move {
            tokio::time::timeout(PUBLIC_CONNECTION_TIMEOUT, async {
              let (access, snapshot) = access.pin_public_context().await.ok_or("missing public generation")?;
              let (reader, writer) = split(stream);
              serve_mcp_stream(
                reader,
                writer,
                BrokerRequestContext {
                  access,
                  snapshot,
                  selector,
                  skills_selector,
                  project_map,
                  // The public broker authenticates through its verified
                  // generation, not through the operator token store.
                  tokens: None,
                  agents: None,
                  #[cfg(test)]
                  public_binding: None,
                },
                Some(1),
              )
              .await
            })
            .await
          });
        }
        Err(error) => break Err(format!("public MCP broker accept failed: {error}")),
      },
      joined = connections.join_next(), if !connections.is_empty() => {
        let _ = joined;
      }
    }
  };
  connections.abort_all();
  while connections.join_next().await.is_some() {}
  if result.is_err() {
    request_public_session_stop(&access);
  }
  result
}

const fn public_connection_capacity(active: usize) -> bool {
  active < MAX_PUBLIC_CONNECTIONS
}

fn request_public_session_stop(access: &BrokerAccess) {
  let Some(generation) = access.public_generation.clone() else {
    return;
  };
  std::thread::spawn(move || {
    let slot = Arc::clone(&generation.blocking_lock().session);
    cleanup_abandoned_public_start(slot);
  });
}

#[expect(
  clippy::too_many_arguments,
  reason = "Builds the per-connection BrokerRequestContext from the listener inputs"
)]
async fn handle(
  stream: UnixStream,
  access: BrokerAccess,
  launcher: PathBuf,
  selector: Option<PathBuf>,
  skills_selector: Option<PathBuf>,
  project_map: Option<PathBuf>,
  tokens: Option<api::tokens::TokenStore>,
  agents: Option<api::agents::AgentStore>,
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
      tokens,
      agents,
      #[cfg(test)]
      public_binding: None,
    },
    Some(1),
  )
  .await
}

/// §4.2: authenticate one owner-broker request and send it through the same
/// [`api::gate`] the HTTP API uses (§3.3), so the Unix socket stops being
/// owner-equivalent. `Err` carries the refusal message; the caller turns it
/// into a JSON-RPC error, or drops a notification (which has no `id`).
fn authorize_owner_request(request: &Value, tokens: &api::tokens::TokenStore) -> StdResult<(), &'static str> {
  let Some(header) = request.get("authorization").and_then(Value::as_str) else {
    return Err("MCP credential required");
  };
  let Some(opaque) = header.strip_prefix("Bearer ") else {
    return Err("MCP credential required");
  };
  let Some(principal) = tokens.verify(opaque) else {
    return Err("invalid or expired MCP credential");
  };
  // The owner session serves internal entries; anything less is refused
  // before dispatch — the same decision function `Guarded` calls over HTTP.
  api::gate(&principal, api::Action::Read, api::Visibility::Internal)
    .map_err(|_| "credential does not grant access to this vault")
}

/// Who one owner-broker request authenticated as: a gateway-token
/// principal (the §4.2 read gate), or a §8 agent identity bound to
/// the proposal tools only.
enum BrokerPrincipal {
  Gateway,
  Agent(api::agents::AgentIdentity),
}

/// Resolves the request's Bearer credential against the gateway
/// tokens first, then — only when the credential is unverifiable
/// as a token — against the agent store. A credential that verifies
/// as a token but clears no gate is refused outright, never
/// re-tried as an agent secret; refusal messages stay identical
/// either way, so the response never reveals which store failed.
fn resolve_broker_principal(
  request: &Value,
  tokens: Option<&api::tokens::TokenStore>,
  agents: Option<&api::agents::AgentStore>,
) -> StdResult<BrokerPrincipal, &'static str> {
  let Some(tokens) = tokens else {
    // With no token store the gate is off unless an agent store is
    // configured (the production broker always configures both).
    return agents.map_or(Ok(BrokerPrincipal::Gateway), |store| {
      resolve_agent_principal(request, store)
    });
  };
  match authorize_owner_request(request, tokens) {
    Ok(()) => Ok(BrokerPrincipal::Gateway),
    Err("invalid or expired MCP credential") => agents.map_or(Err("invalid or expired MCP credential"), |store| {
      resolve_agent_principal(request, store)
    }),
    Err(message) => Err(message),
  }
}

fn resolve_agent_principal(
  request: &Value,
  agents: &api::agents::AgentStore,
) -> StdResult<BrokerPrincipal, &'static str> {
  let Some(header) = request.get("authorization").and_then(Value::as_str) else {
    return Err("MCP credential required");
  };
  let Some(opaque) = header.strip_prefix("Bearer ") else {
    return Err("MCP credential required");
  };
  agents
    .authenticate(opaque)
    .map(BrokerPrincipal::Agent)
    .ok_or("invalid or expired MCP credential")
}

/// Run one already-authorized request against the bound session (or, in
/// tests, the synthetic public binding).
async fn dispatch_context_request(request: Value, context: &BrokerRequestContext) -> Option<Value> {
  #[cfg(test)]
  if let Some(public_binding) = &context.public_binding {
    return match public_binding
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
    };
  }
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
        // §4.2: with a token store configured the socket is not
        // owner-equivalent — authenticate first, dispatch only when the
        // principal clears the same gate the HTTP API applies. §8: an
        // agent secret authenticates instead, binding this request to
        // that agent's proposal-only surface.
        match resolve_broker_principal(&request, context.tokens.as_ref(), context.agents.as_ref()) {
          Err(message) => {
            // A notification carries no id: it is dropped, never dispatched.
            request.get("id").map(|id| {
              json!({
                "jsonrpc": "2.0",
                "id": id.clone(),
                "error": {"code": -32001, "message": message}
              })
            })
          }
          Ok(BrokerPrincipal::Gateway) => dispatch_context_request(request, &context).await,
          Ok(BrokerPrincipal::Agent(identity)) => {
            let mut agent_context = context.clone();
            agent_context.access.agent = Some(identity);
            dispatch_context_request(request, &agent_context).await
          }
        }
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

#[expect(
  clippy::too_many_lines,
  reason = "Keep generation validation and request dispatch together"
)]
#[expect(
  clippy::significant_drop_tightening,
  reason = "Hold the generation guard through response construction"
)]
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
    let generation_cell = generation;
    let generation = generation_cell.lock().await;
    if generation.epoch != access.expected_epoch {
      return request_id
        .map(|id| json!({"jsonrpc":"2.0","id":id,"error":{"code":-32001,"message":"stale public generation epoch"}}));
    }
    if !generation.accepting {
      return request_id.map(|id| json!({"jsonrpc":"2.0","id":id,"error":{"code":-32001,"message":"public generation replacement is in progress or incomplete"}}));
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
    let public_slot = match generation.session.try_lock() {
      Ok(slot) => slot.validate(&bound_snapshot.commit, generation.epoch),
      Err(std::sync::TryLockError::WouldBlock) => Err("public session is being retired".to_owned()),
      Err(std::sync::TryLockError::Poisoned(_)) => Err("public session slot lock is poisoned".to_owned()),
    };
    if let Err(error) = public_slot {
      return request_id.map(|id| json!({"jsonrpc":"2.0","id":id,"error":{"code":-32001,"message":error}}));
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
    let tool_name = request.pointer("/params/name").and_then(Value::as_str);
    let protocol_method = matches!(
      method,
      "skills/list" | "skills/get" | "resources/list" | "resources/read"
    );
    if protocol_method {
      let params = request.get("params").cloned().unwrap_or_else(|| json!({}));
      let requested_uri = params.get("uri").and_then(Value::as_str).map(str::to_owned);
      let valid = match method {
        "skills/list" | "resources/list" => params.as_object().is_some_and(serde_json::Map::is_empty),
        _ => {
          params.as_object().is_some_and(|object| object.len() == 1)
            && requested_uri
              .as_ref()
              .is_some_and(|uri| !uri.is_empty() && uri.len() <= 4096)
        }
      };
      if !valid {
        return request_id.map(
          |id| json!({"jsonrpc":"2.0","id":id,"error":{"code":-32602,"message":"invalid skill protocol parameters"}}),
        );
      }
      let catalogs = generation.session.try_lock().ok().and_then(|slot| {
        (slot.validate(&bound_snapshot.commit, generation.epoch).is_ok()
          && matches!(slot.client.as_ref(), Some(PublicSessionProcess::Ready(client)) if client.is_usable()))
        .then(|| Some((slot.skill_catalog.clone()?, slot.bundle_catalog.clone()?)))
        .flatten()
      });
      let Some((catalog, bundles)) = catalogs else {
        return request_id.map(|id| json!({"jsonrpc":"2.0","id":id,"error":{"code":-32001,"message":"bound public skill catalogs are unavailable"}}));
      };
      let expected_commit = bound_snapshot.commit.clone();
      let expected_epoch = generation.epoch;
      let source_root = bound_snapshot.source_root.clone();
      let archive = generation.archive.clone();
      let method = method.to_owned();
      drop(generation);
      let deadline = Instant::now() + PUBLIC_MCP_REQUEST_TIMEOUT;
      let result = await_public_deadline(deadline, "public skill protocol", async {
        let commit = expected_commit.clone();
        let generated = tokio::task::spawn_blocking(move || {
          super::skills::public_protocol_result(
            &source_root,
            &catalog,
            &bundles,
            &commit,
            &method,
            requested_uri.as_deref(),
          )
        })
        .await
        .map_err(|error| format!("public skill manifest worker failed: {error}"))??;
        archive
          .verify_public_entries_with_prefixes(&generated.1, &generated.2)
          .await
          .map_err(|error| format!("public skill source verification failed: {error}"))?;
        Ok::<Value, String>(generated.0)
      })
      .await
      .and_then(|value| value);
      let current = generation_cell.lock().await;
      if !current.accepting || current.epoch != expected_epoch || current.archive.commit() != expected_commit {
        return request_id.map(|id| json!({"jsonrpc":"2.0","id":id,"error":{"code":-32001,"message":"public generation changed during request"}}));
      }
      return request_id.map(|id| match result {
        Ok(result) => json!({"jsonrpc":"2.0","id":id,"result":result}),
        Err(message) if message.starts_with("stale snapshot:") => json!({"jsonrpc":"2.0","id":id,"error":{"code":-32001,"message":"stale snapshot: select the current skill again"}}),
        Err(_) => json!({"jsonrpc":"2.0","id":id,"error":{"code":-32001,"message":"public skill resources could not be verified"}}),
      });
    }
    if method == "tools/call" && tool_name == Some("rules_select") {
      let catalog = generation.session.try_lock().ok().and_then(|slot| {
        (slot.validate(&bound_snapshot.commit, generation.epoch).is_ok()
          && matches!(slot.client.as_ref(), Some(PublicSessionProcess::Ready(client)) if client.is_usable()))
        .then(|| slot.rule_catalog.clone())
        .flatten()
      });
      let Some(catalog) = catalog else {
        return request_id.map(|id| json!({"jsonrpc":"2.0","id":id,"error":{"code":-32001,"message":"bound public rule catalog is unavailable"}}));
      };
      let arguments = request
        .pointer("/params/arguments")
        .cloned()
        .unwrap_or_else(|| json!({}));
      let expected_commit = bound_snapshot.commit.clone();
      let expected_epoch = generation.epoch;
      let archive = generation.archive.clone();
      drop(generation);
      let result = await_public_deadline(
        Instant::now() + PUBLIC_MCP_REQUEST_TIMEOUT,
        "public rule selection",
        async {
          let commit = expected_commit.clone();
          let (result, sources) =
            tokio::task::spawn_blocking(move || super::rules::select_catalog(&catalog, &arguments, &commit))
              .await
              // Public broker errors intentionally avoid exposing worker panic details.
              .map_err(|worker_error| format!("public rule selection worker failed: {worker_error}"))?
              .map_err(|error| error.to_string())?;
          archive
            .verify_public_entries_with_prefixes(&sources, &["rules/".to_owned()])
            .await
            .map_err(|error| format!("public rule sources could not be verified: {error}"))?;
          Ok::<Value, String>(result)
        },
      )
      .await
      .and_then(|value| value);
      let current = generation_cell.lock().await;
      if !current.accepting || current.epoch != expected_epoch || current.archive.commit() != expected_commit {
        return request_id.map(|id| json!({"jsonrpc":"2.0","id":id,"error":{"code":-32001,"message":"public generation changed during request"}}));
      }
      return request_id.map(|id| result.map_or_else(
        |_| json!({"jsonrpc":"2.0","id":id,"error":{"code":-32001,"message":"public rule summaries could not be verified"}}),
        |result| bounded_rule_selection_response(&id, &result),
      ));
    }
    let is_selection = method == "tools/call" && tool_name == Some("skills_select");
    let exact_skill_path = (method == "tools/call" && tool_name == Some("bm_read"))
      .then(|| request.pointer("/params/arguments"))
      .flatten()
      .filter(|arguments| arguments.get("exact_source").and_then(Value::as_bool) == Some(true))
      .and_then(|arguments| arguments.get("identifier").and_then(Value::as_str))
      .filter(|path| is_public_skill_path(path));
    if is_selection || exact_skill_path.is_some() {
      let catalog = generation.session.try_lock().ok().and_then(|slot| {
        (slot.validate(&bound_snapshot.commit, generation.epoch).is_ok()
          && matches!(slot.client.as_ref(), Some(PublicSessionProcess::Ready(client)) if client.is_usable()))
        .then(|| slot.skill_catalog.clone())
        .flatten()
      });
      let Some(catalog) = catalog else {
        return request_id.map(|id| json!({"jsonrpc":"2.0","id":id,"error":{"code":-32001,"message":"bound public skill catalog is unavailable"}}));
      };
      if is_selection {
        let result = parse_skill_selection_id(request.pointer("/params/arguments")).and_then(|selection| {
          super::skills::select_catalog(&catalog, &bound_snapshot.commit, selection.skill_id.as_deref())
        });
        return request_id.map(|id| match result {
          Ok(result) => bounded_skill_selection_response(&id, &result),
          Err(message) => json!({"jsonrpc":"2.0","id":id,"error":{"code":-32000,"message":message}}),
        });
      }
      let path = exact_skill_path.expect("skill path or selection");
      if request
        .pointer("/params/arguments/expected_snapshot_commit")
        .and_then(Value::as_str)
        != Some(bound_snapshot.commit.as_str())
        || !super::skills::catalog_contains_path(&catalog, path)
      {
        return request_id.map(|id| json!({"jsonrpc":"2.0","id":id,"error":{"code":-32000,"message":"public skill path is inactive, ambiguous, or has a stale snapshot pin"}}));
      }
    }
    let expected_commit = bound_snapshot.commit.clone();
    let expected_epoch = generation.epoch;
    let bound_snapshot = generation.snapshot.clone();
    let bound_archive = generation.archive.clone();
    let bound_session = Arc::clone(&generation.session);
    drop(generation);
    let response = dispatch_with_authorized_scope(
      request,
      access,
      bound_snapshot,
      (Some(expected_commit.as_str()), Some(bound_archive)),
      Some(bound_session),
      Some(expected_epoch),
      selector,
      skills_selector,
      project_map,
    )
    .await;
    let current = generation_cell.lock().await;
    if !current.accepting || current.epoch != expected_epoch || current.archive.commit() != expected_commit {
      return request_id
        .map(|id| json!({"jsonrpc":"2.0","id":id,"error":{"code":-32001,"message":"public generation changed during request"}}));
    }
    drop(current);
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
    None,
    None,
    selector,
    skills_selector,
    project_map,
  )
  .await
}

#[expect(
  clippy::too_many_arguments,
  clippy::too_many_lines,
  reason = "Keep authorization and dispatch in one operation"
)]
async fn dispatch_with_authorized_scope(
  request: Value,
  access: BrokerAccess,
  snapshot: SnapshotContext,
  binding: (Option<&str>, Option<super::public_generation::VerifiedPublicArchive>),
  public_session: Option<Arc<Mutex<PublicSessionSlot>>>,
  public_epoch: Option<u64>,
  selector: Option<PathBuf>,
  skills_selector: Option<PathBuf>,
  project_map: Option<PathBuf>,
) -> Option<Value> {
  let (bound_commit, public_archive) = binding;
  let public_epoch = public_epoch.unwrap_or(access.expected_epoch);
  let id = request.get("id")?.clone();
  let method = request.get("method").and_then(Value::as_str).unwrap_or_default();
  if access.policy == BrokerPolicy::PublicOnly
    && method == "tools/call"
    && let Some(name) = request.pointer("/params/name").and_then(Value::as_str)
    && matches!(name, "bm_search" | "bm_read")
    && (name == "bm_read"
      || request
        .pointer("/params/arguments/exact_source")
        .and_then(Value::as_bool)
        != Some(true))
  {
    let Some(public_archive) = public_archive.as_ref() else {
      return Some(
        json!({"jsonrpc":"2.0","id":id,"error":{"code":-32001,"message":"verified public archive is unavailable"}}),
      );
    };
    let Some(public_session) = public_session.as_ref() else {
      return Some(
        json!({"jsonrpc":"2.0","id":id,"error":{"code":-32001,"message":"dedicated public MCP session is unavailable"}}),
      );
    };
    let params = request.get("params").cloned().unwrap_or(Value::Null);
    let outcome = dispatch_public_session_tool(
      name,
      &params,
      public_session,
      bound_commit.unwrap_or_default(),
      public_epoch,
      &snapshot,
      public_archive,
    )
    .await;
    return Some(outcome.map_or_else(
      |_| json!({"jsonrpc":"2.0","id":id,"error":{"code":-32001,"message":"public MCP session is unavailable or returned data outside the verified public manifest"}}),
      |result| json!({"jsonrpc":"2.0","id":id,"result":result}),
    ));
  }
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
      "capabilities":{"tools":{"listChanged":false},"resources":{"listChanged":false},"extensions":{"io.modelcontextprotocol/skills":{}}},
      "serverInfo":{"name":format!("{}-vault", configuration::APP_SLUG),"version":"0.1.0"}
    })),
    "initialize" => Ok(json!({
      "protocolVersion":"2024-11-05",
      "capabilities":{
        "tools":{"listChanged":false},
        "resources":{"listChanged":false},
        "extensions":{"io.modelcontextprotocol/skills":{}}
      },
      "serverInfo":{"name":format!("{}-vault", configuration::APP_SLUG),"version":"0.1.0"}
    })),
    "skills/list" | "skills/get" | "resources/list" | "resources/read" => {
      dispatch_skill_protocol_request(
        method,
        request.get("params").cloned().unwrap_or_else(|| json!({})),
        Arc::clone(&access.session),
        snapshot.clone(),
        skills_selector,
        access.policy,
      )
      .await
    }
    "tools/list" => {
      let mut tools = access.tool_list();
      if access.policy == BrokerPolicy::PublicOnly
        && public_session
          .as_ref()
          .is_some_and(|slot| public_session_ready(slot, bound_commit.unwrap_or_default(), public_epoch))
      {
        if let Some(search) = owner_tool_list().as_array().and_then(|tools| tools.first()).cloned() {
          tools.as_array_mut().expect("public tool list is an array").push(search);
        }
        let has_rule_catalog = public_session
          .as_ref()
          .is_some_and(|slot| slot.try_lock().is_ok_and(|slot| slot.rule_catalog.is_some()));
        if has_rule_catalog
          && let Some(selection) = owner_tool_list()
            .as_array()
            .and_then(|tools| {
              tools
                .iter()
                .find(|tool| tool.get("name").and_then(Value::as_str) == Some("rules_select"))
            })
            .cloned()
        {
          tools
            .as_array_mut()
            .expect("public tool list is an array")
            .push(selection);
        }
        let has_catalog = public_session
          .as_ref()
          .is_some_and(|slot| slot.try_lock().is_ok_and(|slot| slot.skill_catalog.is_some()));
        if has_catalog
          && let Some(selection) = owner_tool_list()
            .as_array()
            .and_then(|tools| {
              tools
                .iter()
                .find(|tool| tool.get("name").and_then(Value::as_str) == Some("skills_select"))
            })
            .cloned()
        {
          tools
            .as_array_mut()
            .expect("public tool list is an array")
            .push(selection);
        }
      }
      Ok(json!({"tools":tools}))
    }
    "tools/call" => {
      // §8: an agent-authenticated request reaches the proposal tools
      // and the visibility-filtered read tools (both scoped by
      // `authorize_agent_request`); every other request keeps the
      // read-only tool dispatch.
      if let Some(identity) = access.agent.as_ref() {
        let tool_name = request
          .pointer("/params/name")
          .and_then(Value::as_str)
          .unwrap_or_default();
        if matches!(tool_name, "bm_search" | "bm_read") {
          let visibilities = identity.visibilities.clone();
          dispatch_tool_request(
            request.get("params").cloned().unwrap_or_default(),
            Arc::clone(&access.session),
            snapshot,
            selector,
            skills_selector,
            project_map,
            (access.policy, public_archive, Some(visibilities)),
          )
          .await
        } else {
          dispatch_proposal_tool(
            request.get("params").cloned().unwrap_or_default(),
            identity,
            access.proposals.as_ref(),
          )
          .await
        }
      } else {
        dispatch_tool_request(
          request.get("params").cloned().unwrap_or_default(),
          Arc::clone(&access.session),
          snapshot,
          selector,
          skills_selector,
          project_map,
          (access.policy, public_archive, None),
        )
        .await
      }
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
          .is_some_and(|name| {
            matches!(
              name,
              "rules_select" | "skills_select" | "owner_skills_select" | "owner_skill_bundles_select"
            )
          }) =>
    {
      let name = request
        .pointer("/params/name")
        .and_then(Value::as_str)
        .unwrap_or_default();
      if name == "owner_skill_bundles_select" {
        bounded_owner_bundle_selection_response(&id, &result)
      } else if matches!(name, "skills_select" | "owner_skills_select") {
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
  policy: BrokerPolicy,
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
  if matches!(method, "skills/get" | "resources/read")
    && requested_uri
      .as_deref()
      .is_some_and(|uri| uri.starts_with("owner-skill://"))
  {
    if policy != BrokerPolicy::OwnerVault {
      return Err("owner skill bundle resources are available only through the owner vault connection".into());
    }
    let uri = requested_uri.as_deref().expect("checked owner skill URI").to_owned();
    let visibility = super::skills::owner_skill_uri_visibility(&uri)
      .ok_or_else(|| "owner skill resource URI is invalid".to_owned())?;
    let method = method.to_owned();
    return tokio::task::spawn_blocking(move || {
      call_owner_bundle_protocol(
        &session,
        &snapshot,
        skills_selector.as_deref(),
        visibility,
        &method,
        Some(&uri),
      )
    })
    .await
    .unwrap_or_else(|_| Err("Owner skill bundle request did not complete.".to_owned()));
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

async fn dispatch_owner_skills_select(
  session: Arc<Mutex<SessionSlot>>,
  snapshot: SnapshotContext,
  selector: Option<PathBuf>,
  arguments: Option<&Value>,
) -> StdResult<Value, String> {
  let selection = parse_owner_skill_selection(arguments)?;
  tokio::task::spawn_blocking(move || call_owner_skills_select(&session, &snapshot, selector.as_deref(), &selection))
    .await
    .unwrap_or_else(|_| Err("Owner skill selection did not complete.".to_owned()))
}

async fn dispatch_owner_skill_bundles_select(
  session: Arc<Mutex<SessionSlot>>,
  snapshot: SnapshotContext,
  selector: Option<PathBuf>,
  arguments: Option<&Value>,
) -> StdResult<Value, String> {
  let selection = parse_owner_skill_selection(arguments)?;
  tokio::task::spawn_blocking(move || {
    call_owner_skill_bundles_select(&session, &snapshot, selector.as_deref(), &selection)
  })
  .await
  .unwrap_or_else(|_| Err("Owner skill bundle selection did not complete.".to_owned()))
}

async fn dispatch_exact_owner_skill_source(
  session: Arc<Mutex<SessionSlot>>,
  snapshot: SnapshotContext,
  selector: Option<PathBuf>,
  arguments: Option<&Value>,
  policy: BrokerPolicy,
) -> StdResult<Value, String> {
  if policy != BrokerPolicy::OwnerVault {
    return Err("owner skill exact reads are available only through the owner vault connection".into());
  }
  let arguments = arguments
    .cloned()
    .ok_or_else(|| "owner skill exact read requires arguments".to_owned())?;
  if arguments.get("expected_snapshot_commit").is_none() {
    return Err("owner skill exact_source requires expected_snapshot_commit from owner_skills_select".into());
  }
  tokio::task::spawn_blocking(move || {
    call_exact_owner_skill_source(&session, &snapshot, &arguments, selector.as_deref())
  })
  .await
  .unwrap_or_else(|_| Err("Owner skill exact read did not complete.".to_owned()))
}

async fn dispatch_tool_request(
  params: Value,
  session: Arc<Mutex<SessionSlot>>,
  snapshot: SnapshotContext,
  selector: Option<PathBuf>,
  skills_selector: Option<PathBuf>,
  project_map: Option<PathBuf>,
  scope: (
    BrokerPolicy,
    Option<super::public_generation::VerifiedPublicArchive>,
    Option<Vec<api::Visibility>>,
  ),
) -> StdResult<Value, String> {
  let (policy, public_archive, agent_visibilities) = scope;
  let name = params
    .get("name")
    .and_then(Value::as_str)
    .unwrap_or_default()
    .to_owned();
  let owner_skill_source = params
    .pointer("/arguments/identifier")
    .and_then(Value::as_str)
    .is_some_and(is_owner_skill_path);
  let exact_source = params.pointer("/arguments/exact_source").and_then(Value::as_bool) == Some(true);
  if name == "rules_select" {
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
  } else if name == "skills_select" {
    let snapshot = snapshot.clone();
    tokio::task::spawn_blocking(move || {
      call_skills_select(&session, &snapshot, skills_selector.as_deref(), params.get("arguments"))
    })
    .await
    .unwrap_or_else(|_| Err("Skill selection did not complete.".to_owned()))
  } else if name == "owner_skills_select" {
    if policy != BrokerPolicy::OwnerVault {
      return Err("owner skill selection is available only through the owner vault connection".into());
    }
    dispatch_owner_skills_select(session, snapshot, skills_selector, params.get("arguments")).await
  } else if name == "owner_skill_bundles_select" {
    if policy != BrokerPolicy::OwnerVault {
      return Err("owner skill bundle selection is available only through the owner vault connection".into());
    }
    dispatch_owner_skill_bundles_select(session, snapshot, skills_selector, params.get("arguments")).await
  } else if exact_source && owner_skill_source {
    dispatch_exact_owner_skill_source(session, snapshot, skills_selector, params.get("arguments"), policy).await
  } else if matches!(name.as_str(), "bm_search" | "bm_read") {
    dispatch_read_tool(
      params,
      session,
      snapshot,
      skills_selector,
      policy,
      public_archive,
      agent_visibilities,
    )
    .await
  } else {
    Err(
      "Only bm_search, bm_read, rules_select, skills_select, owner_skills_select, and owner_skill_bundles_select are exposed by the read-only vault connection."
        .to_owned(),
    )
  }
}

/// §8: runs one proposal tool call for an authenticated agent
/// against the shared [`ProposalService`] — the same service the
/// CLI backs, so policy (scope checks, validation, secret scan,
/// idempotency) lives in exactly one place. Agent identity comes
/// from the verified secret, never from the arguments.
async fn dispatch_proposal_tool(
  params: Value,
  identity: &api::agents::AgentIdentity,
  service: Option<&ProposalService>,
) -> StdResult<Value, String> {
  let Some(service) = service else {
    return Err("proposal service is unavailable on this connection".to_owned());
  };
  let name = params
    .get("name")
    .and_then(Value::as_str)
    .unwrap_or_default()
    .to_owned();
  let arguments = params.get("arguments").cloned().unwrap_or_else(|| json!({}));
  if !arguments.is_object() {
    return Err("invalid params: arguments must be an object".to_owned());
  }
  let identity = identity.clone();
  let service = service.clone();
  tokio::task::spawn_blocking(move || proposal_tool(&name, &arguments, &identity, &service))
    .await
    .unwrap_or_else(|_| Err("proposal operation did not complete".to_owned()))
}

fn proposal_tool(
  name: &str,
  arguments: &Value,
  identity: &api::agents::AgentIdentity,
  service: &ProposalService,
) -> StdResult<Value, String> {
  match name {
    "propose_note" => {
      let request = SubmitProposal {
        content: required_string(arguments, "content")?,
        target_path: required_string(arguments, "target_path")?,
        idempotency_key: optional_string(arguments, "idempotency_key")?,
        session_label: optional_string(arguments, "session_label")?,
        task_label: optional_string(arguments, "task_label")?,
      };
      let record = service.submit(identity, &request).map_err(proposal_error_message)?;
      Ok(proposal_tool_result(&proposal_record_json(&record)))
    }
    "proposal_list" => {
      let status = match optional_string(arguments, "status")? {
        None => None,
        Some(raw) => Some(proposal_status(&raw).ok_or_else(|| {
          format!("invalid params: unknown proposal status `{raw}`; use pending, approved, rejected, or expired")
        })?),
      };
      let proposals = service.list().map_err(proposal_error_message)?;
      let own = proposals
        .iter()
        .filter(|record| record.agent_id == identity.id && status.is_none_or(|wanted| record.status == wanted))
        .map(proposal_record_json)
        .collect::<Vec<_>>();
      Ok(proposal_tool_result(&json!({"proposals": own})))
    }
    "proposal_show" => {
      let id = required_string(arguments, "id")?;
      let record = service.get(&id).map_err(proposal_error_message)?;
      // Own proposals only: another agent's proposal is
      // indistinguishable from one that does not exist.
      if record.as_ref().is_none_or(|record| record.agent_id != identity.id) {
        return Err(format!("no such proposal: {id}"));
      }
      let record = record.expect("checked above");
      let mut payload = proposal_record_json(&record);
      if record.status == api::proposals::ProposalStatus::Pending
        && let Value::Object(fields) = &mut payload
      {
        let diff = service.diff(&id).map_err(proposal_error_message)?;
        fields.insert("diff".to_owned(), Value::String(diff));
      }
      Ok(proposal_tool_result(&payload))
    }
    _ => Err(format!("unknown proposal tool: {name}")),
  }
}

/// The stored spelling of a lifecycle status, or `None` outside it.
fn proposal_status(raw: &str) -> Option<api::proposals::ProposalStatus> {
  use api::proposals::ProposalStatus;
  match raw {
    "pending" => Some(ProposalStatus::Pending),
    "approved" => Some(ProposalStatus::Approved),
    "rejected" => Some(ProposalStatus::Rejected),
    "expired" => Some(ProposalStatus::Expired),
    _ => None,
  }
}

/// One proposal record as the proposal tools report it.
fn proposal_record_json(record: &api::proposals::ProposalRecord) -> Value {
  json!({
    "id": record.id,
    "agent_id": record.agent_id,
    "agent_name": record.agent_name,
    "operation": record.operation.label(),
    "target_path": record.target_path,
    "visibility": match record.visibility {
      api::Visibility::Private => "private",
      api::Visibility::Internal => "internal",
      api::Visibility::Public => "public",
    },
    "area": record.area,
    "base_commit": record.base_commit,
    "prior_blob": record.prior_blob,
    "idempotency_key": record.idempotency_key,
    "session_label": record.session_label,
    "task_label": record.task_label,
    "status": record.status.label(),
    "created": record.created,
    "decided_at": record.decided_at,
    "decision_commit": record.decision_commit,
  })
}

/// Wraps a proposal payload in the content envelope the other
/// broker tools return.
fn proposal_tool_result(payload: &Value) -> Value {
  let text = serde_json::to_string(payload).expect("proposal result encodes");
  json!({"content":[{"type":"text","text":text}],"structuredContent":payload})
}

/// Service failures as tool errors, keeping validation diagnostics
/// (which never echo proposal bytes) actionable for the agent.
fn proposal_error_message(error: ProposalError) -> String {
  match error {
    ProposalError::Validation(diagnostics) => format!("proposal validation failed: {}", diagnostics.join("; ")),
    other => other.to_string(),
  }
}

fn required_string(arguments: &Value, field: &str) -> StdResult<String, String> {
  arguments
    .get(field)
    .and_then(Value::as_str)
    .map(ToOwned::to_owned)
    .ok_or_else(|| format!("invalid params: {field} is required and must be a string"))
}

fn optional_string(arguments: &Value, field: &str) -> StdResult<Option<String>, String> {
  match arguments.get(field) {
    None | Some(Value::Null) => Ok(None),
    Some(Value::String(value)) => Ok(Some(value.clone())),
    Some(_) => Err(format!("invalid params: {field} must be a string")),
  }
}

async fn dispatch_read_tool(
  params: Value,
  session: Arc<Mutex<SessionSlot>>,
  snapshot: SnapshotContext,
  skills_selector: Option<PathBuf>,
  policy: BrokerPolicy,
  public_archive: Option<super::public_generation::VerifiedPublicArchive>,
  agent_visibilities: Option<Vec<api::Visibility>>,
) -> StdResult<Value, String> {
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
  if exact_source && public_skill_source && !expected_snapshot {
    return Err("public skill exact_source requires expected_snapshot_commit from skills_select".to_owned());
  }
  if name == "bm_read" && expected_snapshot && !exact_source {
    return Err("expected_snapshot_commit requires exact_source: true".to_owned());
  }
  let arguments = fixed_project_arguments(&name, params.get("arguments").cloned().unwrap_or_default());
  // §8: an agent reads only inside its visibility allowlist. The
  // check runs before any backend or snapshot read, and a denied
  // read is indistinguishable from a missing entry.
  let is_search = name == "bm_search";
  if name == "bm_read"
    && let Some(visibilities) = agent_visibilities.as_deref()
  {
    agent_read_check(&arguments, visibilities)?;
  }
  let result = tokio::task::spawn_blocking(move || {
    if exact_source {
      if public_skill_source {
        return call_exact_skill_source(&session, &snapshot, &arguments, skills_selector.as_deref());
      }
      return call_exact_source(&session, &snapshot, &arguments);
    }
    let mut session = session
      .lock()
      .map_err(|error| format!("Vault MCP session lock poisoned: {error}"))?;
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
    let result = call_active_tool(
      &mut session,
      &snapshot,
      &name,
      &arguments,
      policy != BrokerPolicy::PublicOnly,
    );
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
    let body = public_exact_source_body(&result, public_archive.commit())?;
    public_archive
      .verify_public_entry(public_path, body.as_bytes())
      .await
      .map_err(|error| format!("served public source differs from the verified Git manifest: {error}"))?;
  }
  // §8: agent search hits are filtered to the agent's visibility
  // allowlist (and rebuilt from the filtered entries) before they
  // leave the broker; gateway results pass through verbatim above.
  if is_search && let Some(visibilities) = agent_visibilities.as_deref() {
    return filter_agent_search_result(&result, visibilities);
  }
  Ok(result)
}

/// §8: whether a vault-relative path sits inside an agent's
/// visibility allowlist. The first segment names the band; anything
/// unparseable is outside every allowlist (fail closed).
fn agent_path_visible(path: &str, visibilities: &[api::Visibility]) -> bool {
  let first = path.split('/').next().unwrap_or_default();
  api::Visibility::try_parse(first).is_ok_and(|band| visibilities.contains(&band))
}

/// §8: refuses an agent `bm_read` outside the caller's allowlist
/// before any read happens, in the same words as a missing entry.
fn agent_read_check(arguments: &Value, visibilities: &[api::Visibility]) -> StdResult<(), String> {
  let identifier = arguments.pointer("/identifier").and_then(Value::as_str);
  if let Some(identifier) = identifier
    && !agent_path_visible(identifier, visibilities)
  {
    return Err(format!("no such entry: {identifier}"));
  }
  Ok(())
}

/// §8: drops search hits outside the agent's visibility allowlist
/// and rebuilds the text content from the filtered structured
/// entries, so backend snippet text belonging to a dropped entry
/// can never reach the agent — the public sanitizer's discipline,
/// generalized from the one public band to the agent's allowlist.
/// Malformed or conflicting result sets fail closed.
fn filter_agent_search_result(result: &Value, visibilities: &[api::Visibility]) -> StdResult<Value, String> {
  let mut result_sets = Vec::new();
  if let Some(entries) = result.pointer("/structuredContent/results").and_then(Value::as_array) {
    result_sets.push(entries.clone());
  }
  if let Some(content) = result.get("content").and_then(Value::as_array) {
    for text in content
      .iter()
      .filter_map(|block| block.get("text").and_then(Value::as_str))
    {
      if let Ok(candidate) = serde_json::from_str::<Value>(text)
        && let Some(entries) = candidate.get("results").and_then(Value::as_array)
      {
        result_sets.push(entries.clone());
      }
    }
  }
  let Some(entries) = result_sets.first() else {
    return Err("agent search result has no structured result entries".into());
  };
  if result_sets.iter().skip(1).any(|other| other != entries) {
    return Err("agent search result contains conflicting entry sets".into());
  }
  let mut kept = Vec::new();
  for entry in entries {
    let path = entry
      .get("file_path")
      .and_then(Value::as_str)
      .ok_or_else(|| "agent search result contains an entry without file_path".to_owned())?;
    super::snapshot::validate_vault_path(path).map_err(|error| error.web_message())?;
    if agent_path_visible(path, visibilities) {
      kept.push(entry.clone());
    }
  }
  let structured = json!({"results": kept});
  let text = serde_json::to_string(&structured).expect("agent search result encodes");
  Ok(json!({"content":[{"type":"text","text":text}],"structuredContent":structured}))
}

fn public_exact_source_body<'a>(response: &'a Value, expected_commit: &str) -> StdResult<&'a str, String> {
  let Some(response) = response.as_object() else {
    return Err("exact public source response is not an object".into());
  };
  if response.len() != 2 || !response.contains_key("content") || !response.contains_key("structuredContent") {
    return Err("exact public source response has unverified fields".into());
  }
  let content = response
    .get("content")
    .and_then(Value::as_array)
    .filter(|content| content.len() == 1)
    .and_then(|content| content.first())
    .and_then(Value::as_object)
    .ok_or_else(|| "exact public source response must contain exactly one text block".to_owned())?;
  if content.len() != 2 || content.get("type").and_then(Value::as_str) != Some("text") {
    return Err("exact public source response contains an unsupported content block".into());
  }
  let body = content
    .get("text")
    .and_then(Value::as_str)
    .ok_or_else(|| "exact public source response has no text body".to_owned())?;
  let metadata = response
    .get("structuredContent")
    .and_then(Value::as_object)
    .ok_or_else(|| "exact public source response has invalid metadata".to_owned())?;
  if metadata.len() != 2 || metadata.get("snapshot_commit").and_then(Value::as_str) != Some(expected_commit) {
    return Err("exact public source response metadata does not match the bound generation".into());
  }
  let claimed_digest = metadata
    .get("source_sha256")
    .and_then(Value::as_str)
    .ok_or_else(|| "exact public source response has no source digest".to_owned())?;
  if claimed_digest != sha256_hex(body.as_bytes()) {
    return Err("exact public source response digest does not match its text body".into());
  }
  Ok(body)
}

fn sha256_hex(bytes: &[u8]) -> String {
  let mut digest_hex = String::with_capacity(64);
  for byte in Sha256::digest(bytes) {
    write!(&mut digest_hex, "{byte:02x}").expect("writing to a string cannot fail");
  }
  digest_hex
}

fn public_session_ready(slot: &Arc<Mutex<PublicSessionSlot>>, commit: &str, epoch: u64) -> bool {
  slot.try_lock().is_ok_and(|slot| {
    slot.validate(commit, epoch).is_ok()
      && matches!(slot.client.as_ref(), Some(PublicSessionProcess::Ready(client)) if client.is_usable())
  })
}

async fn dispatch_public_session_tool(
  name: &str,
  params: &Value,
  slot: &Arc<Mutex<PublicSessionSlot>>,
  commit: &str,
  epoch: u64,
  snapshot: &SnapshotContext,
  archive: &super::public_generation::VerifiedPublicArchive,
) -> StdResult<Value, String> {
  let arguments = params
    .get("arguments")
    .and_then(Value::as_object)
    .ok_or_else(|| "public MCP tool arguments are invalid".to_owned())?;
  let (tool_name, fixed_arguments, requested_path) = match name {
    "bm_search" => {
      let query = arguments
        .get("query")
        .and_then(Value::as_str)
        .filter(|query| !query.is_empty() && query.len() <= MAX_PUBLIC_QUERY_BYTES)
        .ok_or_else(|| "public MCP search query is invalid".to_owned())?;
      (
        "bm_search",
        json!({
          "query":query,
          "mode":"text",
          "output_format":"json",
          "page_size":MAX_PUBLIC_SEARCH_RESULTS,
          "project":PUBLIC_BASIC_MEMORY_PROJECT
        }),
        None,
      )
    }
    "bm_read" => {
      if arguments.get("exact_source").is_some_and(|value| !value.is_boolean()) {
        return Err("public exact_source must be a boolean".into());
      }
      if arguments.get("exact_source").and_then(Value::as_bool) == Some(true)
        && arguments.get("expected_snapshot_commit").and_then(Value::as_str) != Some(commit)
      {
        return Err("snapshot-pinned public rule reads require the current commit".into());
      }
      if let Some(expected) = arguments.get("expected_snapshot_commit")
        && expected.as_str() != Some(commit)
      {
        return Err("stale snapshot: requested snapshot does not match the public generation".into());
      }
      let path = arguments
        .get("identifier")
        .and_then(Value::as_str)
        .ok_or_else(|| "public MCP read path is invalid".to_owned())?;
      super::snapshot::validate_vault_path(path).map_err(|error| error.web_message())?;
      if !path.starts_with("public/") || path.len() > MAX_PUBLIC_PATH_BYTES {
        return Err("public MCP read path is outside the public tree".into());
      }
      (
        "bm_read",
        json!({"identifier":path,"project":PUBLIC_BASIC_MEMORY_PROJECT}),
        Some(path.to_owned()),
      )
    }
    _ => return Err("public MCP client tool is not permitted".into()),
  };
  let deadline = Instant::now() + PUBLIC_MCP_REQUEST_TIMEOUT;
  let slot = Arc::clone(slot);
  let expected_commit = commit.to_owned();
  let result = tokio::task::spawn_blocking(move || {
    let mut slot = slot
      .lock()
      .map_err(|error| format!("Public MCP session slot lock poisoned: {error}"))?;
    slot.validate(&expected_commit, epoch)?;
    match slot.client.as_mut() {
      Some(PublicSessionProcess::Ready(client)) if client.is_usable() => {
        client.call_tool(tool_name, &fixed_arguments, deadline)
      }
      Some(PublicSessionProcess::Ready(_)) => Err("public MCP transport is unavailable; reconnect is required".into()),
      Some(PublicSessionProcess::Failed(_)) => Err("public MCP handshake did not complete".into()),
      None => Err("public MCP client is not installed".into()),
    }
  });
  let result = match tokio::time::timeout_at(tokio::time::Instant::from_std(deadline), result).await {
    Ok(Ok(result)) => result?,
    Ok(Err(error)) => return Err(format!("public MCP request worker failed: {error}")),
    Err(_) => return Err("public MCP request deadline elapsed".into()),
  };
  let resolved = snapshot
    .explicit_snapshot
    .as_ref()
    .ok_or_else(|| "public MCP request requires an explicit snapshot".to_owned())?;
  match (name, requested_path) {
    ("bm_search", None) => sanitize_public_search_result(&result, resolved, archive).await,
    ("bm_read", Some(path)) => sanitized_public_source_response(&path, &result, resolved, archive).await,
    _ => Err("public MCP request shape is invalid".into()),
  }
}

async fn sanitized_public_source_response(
  path: &str,
  result: &Value,
  snapshot: &ResolvedSnapshot,
  archive: &super::public_generation::VerifiedPublicArchive,
) -> StdResult<Value, String> {
  if result.get("isError").is_some_and(|value| value != &Value::Bool(false)) {
    return Err("public MCP read returned an error result".into());
  }
  super::snapshot::validate_vault_path(path).map_err(|error| error.web_message())?;
  let relative = path
    .strip_prefix("public/")
    .filter(|_| path.starts_with("public/"))
    .ok_or_else(|| "public source path is outside the public tree".to_owned())?;
  let bytes = super::skills::read_snapshot_file(&snapshot.source_root, Path::new(path), super::MAX_ENTRY_BYTES)?;
  let body = String::from_utf8(bytes.clone()).map_err(|error| format!("public source is not valid UTF-8: {error}"))?;
  let prepared = super::skills::read_snapshot_file(archive.mirror_root(), Path::new(path), super::MAX_ENTRY_BYTES)?;
  let prepared =
    String::from_utf8(prepared).map_err(|error| format!("prepared public source is not valid UTF-8: {error}"))?;
  let returned_text = result
    .get("content")
    .and_then(Value::as_array)
    .filter(|blocks| !blocks.is_empty())
    .ok_or_else(|| "public MCP read result has no content blocks".to_owned())?
    .iter()
    .map(|block| {
      if block.get("type").and_then(Value::as_str) != Some("text") {
        return Err("public MCP read returned a non-text content block".to_owned());
      }
      block
        .get("text")
        .and_then(Value::as_str)
        .ok_or_else(|| "public MCP read returned an invalid text block".to_owned())
    })
    .collect::<StdResult<Vec<_>, _>>()?
    .join("\n");
  if returned_text.replace("\r\n", "\n") != prepared.replace("\r\n", "\n") {
    return Err("public MCP read content does not match the requested prepared source".into());
  }
  archive
    .verify_public_entry(relative, &bytes)
    .await
    .map_err(|error| format!("public source differs from the verified Git manifest: {error}"))?;
  if snapshot.current_commit().as_deref() != Some(archive.commit()) {
    return Err("public source snapshot changed while constructing the response".into());
  }
  Ok(json!({
    "content":[{"type":"text","text":body}],
    "structuredContent":{"source_sha256":sha256_hex(&bytes),"snapshot_commit":archive.commit()}
  }))
}

async fn sanitize_public_search_result(
  result: &Value,
  snapshot: &ResolvedSnapshot,
  archive: &super::public_generation::VerifiedPublicArchive,
) -> StdResult<Value, String> {
  if result.get("isError").is_some_and(|value| value != &Value::Bool(false)) {
    return Err("public MCP search returned an error result".into());
  }
  let paths = public_search_paths(result)?;
  if paths.len() > MAX_PUBLIC_SEARCH_RESULTS {
    return Err("public MCP search returned too many results".into());
  }
  let mut seen = Vec::with_capacity(paths.len());
  let mut entries = Vec::with_capacity(paths.len());
  let mut response_bytes = 0usize;
  for path in paths {
    super::snapshot::validate_vault_path(&path).map_err(|error| error.web_message())?;
    if !path.starts_with("public/") || seen.contains(&path) {
      return Err("public MCP search returned an invalid or duplicate public path".into());
    }
    seen.push(path.clone());
    let bytes = super::skills::read_snapshot_file(&snapshot.source_root, Path::new(&path), super::MAX_ENTRY_BYTES)?;
    let body = String::from_utf8(bytes.clone())
      .map_err(|error| format!("public MCP search matched a non-UTF-8 public source entry: {error}"))?;
    let relative = path
      .strip_prefix("public/")
      .ok_or_else(|| "public MCP search path is outside the public tree".to_owned())?;
    archive
      .verify_public_entry(relative, &bytes)
      .await
      .map_err(|error| format!("public MCP search path or source bytes differ from the verified manifest: {error}"))?;
    response_bytes = response_bytes.saturating_add(path.len()).saturating_add(body.len());
    if response_bytes > MAX_PUBLIC_SEARCH_RESPONSE_BYTES {
      return Err("sanitized public MCP search response exceeds its byte limit".into());
    }
    entries.push(json!({
      "file_path":path,
      "source_text":body,
      "source_sha256":sha256_hex(&bytes),
      "snapshot_commit":archive.commit()
    }));
  }
  if snapshot.current_commit().as_deref() != Some(archive.commit()) {
    return Err("public MCP search snapshot changed while constructing the response".into());
  }
  let structured = json!({"results":entries});
  let content_text =
    serde_json::to_string(&structured).map_err(|error| format!("encode sanitized public search response: {error}"))?;
  let response = json!({
    "content":[{"type":"text","text":content_text}],
    "structuredContent":structured
  });
  let response_size = serde_json::to_vec(&response)
    .map_err(|error| format!("measure sanitized public search response: {error}"))?
    .len();
  if response_size > MAX_PUBLIC_SEARCH_RESPONSE_BYTES {
    return Err("sanitized public MCP search response exceeds its byte limit".into());
  }
  Ok(response)
}

fn public_search_paths(result: &Value) -> StdResult<Vec<String>, String> {
  let mut result_sets = Vec::new();
  if let Some(entries) = result.pointer("/structuredContent/results").and_then(Value::as_array) {
    result_sets.push(entries.clone());
  }
  if let Some(content) = result.get("content").and_then(Value::as_array) {
    for text in content
      .iter()
      .filter_map(|block| block.get("text").and_then(Value::as_str))
    {
      if let Ok(candidate) = serde_json::from_str::<Value>(text)
        && let Some(entries) = candidate.get("results").and_then(Value::as_array)
      {
        result_sets.push(entries.clone());
      }
    }
  }
  let Some(entries) = result_sets.first() else {
    return Err("public MCP search result has no structured result entries".into());
  };
  if result_sets.iter().skip(1).any(|other| other != entries) {
    return Err("public MCP search result contains conflicting entry sets".into());
  }
  entries
    .iter()
    .map(|entry| {
      let relative = entry
        .get("file_path")
        .and_then(Value::as_str)
        .ok_or_else(|| "public MCP search result contains an entry without file_path".to_owned())?;
      if !relative.starts_with("public/") {
        return Err("public MCP search path is outside the public tree".to_owned());
      }
      let path = relative.to_owned();
      super::snapshot::validate_vault_path(&path).map_err(|error| error.web_message())?;
      Ok(path)
    })
    .collect()
}

fn call_skill_protocol(
  session: &Mutex<SessionSlot>,
  context: &SnapshotContext,
  _selector: Option<&Path>,
  method: &str,
  requested_uri: Option<&str>,
) -> StdResult<Value, String> {
  let mut active = session
    .lock()
    .map_err(|error| format!("Vault MCP session lock poisoned: {error}"))?;
  let snapshot = pin_snapshot(
    &mut active,
    context,
    "The active snapshot has no pristine source tree for skill delivery.",
  )?;
  let result = skill_protocol_result(&snapshot.source_root, &snapshot.commit, method, requested_uri)?;
  if snapshot.current_commit().as_deref() != Some(snapshot.commit.as_str()) {
    return Err("stale snapshot: active vault snapshot changed while serving the skill resource".into());
  }
  drop(active);
  Ok(result)
}

fn call_owner_bundle_protocol(
  session: &Mutex<SessionSlot>,
  context: &SnapshotContext,
  _selector: Option<&Path>,
  visibility: &str,
  method: &str,
  requested_uri: Option<&str>,
) -> StdResult<Value, String> {
  let mut active = session
    .lock()
    .map_err(|error| format!("Vault MCP session lock poisoned: {error}"))?;
  let snapshot = pin_snapshot(
    &mut active,
    context,
    "The active snapshot has no pristine source tree for owner bundle delivery.",
  )?;
  let result = super::skills::owner_bundle_protocol_result(
    &snapshot.source_root,
    &snapshot.commit,
    visibility,
    method,
    requested_uri,
  )?;
  if snapshot.current_commit().as_deref() != Some(snapshot.commit.as_str()) {
    return Err("stale snapshot: active vault snapshot changed while serving the owner skill resource".into());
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

fn bounded_owner_bundle_selection_response(id: &Value, result: &Value) -> Value {
  let response = json!({"jsonrpc":"2.0","id":id,"result":result});
  let serialized_size = serde_json::to_vec(&response).map_or(usize::MAX, |serialized| serialized.len());
  if serialized_size <= MAX_OWNER_BUNDLE_SELECTION_RESPONSE_BYTES {
    return response;
  }
  json!({
    "jsonrpc":"2.0",
    "id":id,
    "error":{
      "code":-32000,
      "message":"Owner skill bundle selection exceeds the 4,000,000-byte delivery limit; no partial manifest was returned."
    }
  })
}

#[cfg(test)]
#[test]
fn owner_bundle_selection_response_uses_the_manifest_limit() {
  let id = json!(1);
  let within_manifest_limit = json!({"structuredContent":{"data":"x".repeat(9_000)}});
  let response = bounded_owner_bundle_selection_response(&id, &within_manifest_limit);
  assert_eq!(response.get("result"), Some(&within_manifest_limit));
  assert!(response.get("error").is_none());

  let over_limit = json!({"structuredContent":{"data":"x".repeat(MAX_OWNER_BUNDLE_SELECTION_RESPONSE_BYTES)}});
  let response = bounded_owner_bundle_selection_response(&id, &over_limit);
  assert!(response.get("result").is_none());
  assert!(
    response
      .pointer("/error/message")
      .and_then(Value::as_str)
      .is_some_and(|message| message.contains("4,000,000-byte delivery limit"))
  );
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
    .map_err(|error| format!("Vault MCP session lock poisoned: {error}"))?;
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
  _selector: Option<&Path>,
) -> StdResult<Value, String> {
  let mut active = session
    .lock()
    .map_err(|error| format!("Vault MCP session lock poisoned: {error}"))?;
  let snapshot = pin_snapshot(
    &mut active,
    context,
    "The active snapshot has no pristine source tree for skill delivery.",
  )?;
  let expected = arguments
    .get("expected_snapshot_commit")
    .and_then(Value::as_str)
    .ok_or_else(|| "public skill exact_source requires expected_snapshot_commit from skills_select".to_owned())?;
  if expected != snapshot.commit {
    return Err("The active snapshot changed after selection; select again.".into());
  }
  let identifier = arguments
    .get("identifier")
    .and_then(Value::as_str)
    .ok_or_else(|| "exact_source requires an entry path from bm_search".to_owned())?;
  super::snapshot::validate_vault_path(identifier).map_err(|error| error.web_message())?;
  let selection = select_skill_summaries(
    &snapshot.source_root,
    &snapshot.commit,
    None,
    Some(identifier),
    None,
    None,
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
  super::snapshot::validate_vault_path(identifier).map_err(|error| error.web_message())?;
  if !is_exact_source_path(identifier) {
    return Err("exact_source is limited to Markdown entries under visibility-level rules or selected skills.".into());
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
      .map_err(|error| format!("The requested path is not present in the active archived vault: {error}"))?;
    if metadata.file_type().is_symlink() || !metadata.is_dir() {
      return Err("The archived vault path contains a symlink or a non-directory component.".into());
    }
  }
  let mut component_path = source_root.clone();
  let mut components = Path::new(identifier).components().peekable();
  while let Some(component) = components.next() {
    component_path.push(component.as_os_str());
    let metadata = fs::symlink_metadata(&component_path)
      .map_err(|error| format!("The requested path is not present in the active archived vault: {error}"))?;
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
    .map_err(|error| format!("The requested path is not present in the active archived vault: {error}"))?;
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
    .map_err(|error| format!("The requested archived entry is not valid UTF-8 Markdown: {error}"))?;
  let sha256 = sha256_hex(&bytes);
  Ok(json!({
    "content": [{"type":"text","text":source}],
    "structuredContent": {"source_sha256":sha256,"snapshot_commit":snapshot.commit}
  }))
}

fn call_rules_select(
  session: &Mutex<SessionSlot>,
  context: &SnapshotContext,
  _selector: Option<&Path>,
  project_map: Option<&Path>,
  arguments: &Value,
) -> StdResult<Value, String> {
  let mut active = session
    .lock()
    .map_err(|error| format!("Vault MCP session lock poisoned: {error}"))?;
  let snapshot = pin_snapshot(
    &mut active,
    context,
    "The active snapshot has no pristine source tree for rule selection.",
  )?;
  let Some(project_map) = project_map else {
    return Err("Rule selection resources are unavailable in this app installation.".into());
  };
  let result = select_summaries(&snapshot.source_root, project_map, arguments, &snapshot.commit)
    .map_err(|error| error.to_string());
  if snapshot.current_commit().as_deref() != Some(snapshot.commit.as_str()) {
    return Err("stale snapshot: active vault snapshot changed while selecting rules".into());
  }
  drop(active);
  result
}

fn call_skills_select(
  session: &Mutex<SessionSlot>,
  context: &SnapshotContext,
  _selector: Option<&Path>,
  arguments: Option<&Value>,
) -> StdResult<Value, String> {
  let selection = parse_skill_selection_id(arguments)?;
  let mut active = session
    .lock()
    .map_err(|error| format!("Vault MCP session lock poisoned: {error}"))?;
  let snapshot = pin_snapshot(
    &mut active,
    context,
    "The active snapshot has no pristine source tree for skill selection.",
  )?;
  let result = select_skill_summaries(
    &snapshot.source_root,
    &snapshot.commit,
    selection.skill_id.as_deref(),
    None,
    selection.area.as_deref(),
    selection.version.as_deref(),
  );
  drop(active);
  result
}

fn call_owner_skills_select(
  session: &Mutex<SessionSlot>,
  context: &SnapshotContext,
  _selector: Option<&Path>,
  selection: &OwnerSkillSelection,
) -> StdResult<Value, String> {
  let mut active = session
    .lock()
    .map_err(|error| format!("Vault MCP session lock poisoned: {error}"))?;
  let snapshot = pin_snapshot(
    &mut active,
    context,
    "The active snapshot has no pristine source tree for owner skill selection.",
  )?;
  let result = super::skills::select_owner_summaries(
    &snapshot.source_root,
    &snapshot.commit,
    &selection.visibility,
    selection.skill_id.as_deref(),
    None,
    selection.area.as_deref(),
    selection.version.as_deref(),
  );
  drop(active);
  result
}

fn call_owner_skill_bundles_select(
  session: &Mutex<SessionSlot>,
  context: &SnapshotContext,
  _selector: Option<&Path>,
  selection: &OwnerSkillSelection,
) -> StdResult<Value, String> {
  let mut active = session
    .lock()
    .map_err(|error| format!("Vault MCP session lock poisoned: {error}"))?;
  let snapshot = pin_snapshot(
    &mut active,
    context,
    "The active snapshot has no pristine source tree for owner skill bundle selection.",
  )?;
  let result = super::skills::owner_bundle_selection_result(
    &snapshot.source_root,
    &snapshot.commit,
    &selection.visibility,
    selection.skill_id.as_deref(),
  );
  if snapshot.current_commit().as_deref() != Some(snapshot.commit.as_str()) {
    return Err("stale snapshot: active vault snapshot changed while selecting owner skill bundles".into());
  }
  drop(active);
  result
}

#[derive(Clone)]
struct OwnerSkillSelection {
  visibility: String,
  skill_id: Option<String>,
  area: Option<String>,
  version: Option<String>,
}

fn parse_owner_skill_selection(arguments: Option<&Value>) -> StdResult<OwnerSkillSelection, String> {
  let invalid =
    || "owner_skills_select requires visibility internal or private and an optional valid exact id".to_owned();
  let object = arguments.and_then(Value::as_object).ok_or_else(invalid)?;
  if object
    .keys()
    .any(|key| !matches!(key.as_str(), "visibility" | "id" | "area" | "version"))
  {
    return Err(invalid());
  }
  let visibility = object
    .get("visibility")
    .and_then(Value::as_str)
    .filter(|visibility| matches!(*visibility, "internal" | "private"))
    .ok_or_else(invalid)?;
  let skill_id = match object.get("id") {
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
  };
  let area = match object.get("area") {
    None => None,
    Some(value) => {
      let a = value.as_str().ok_or_else(invalid)?;
      if !matches!(a, "skills" | "rules" | "memory") {
        return Err(invalid());
      }
      Some(a.to_owned())
    }
  };
  let version = match object.get("version") {
    None => None,
    Some(value) => {
      let v = value.as_str().ok_or_else(invalid)?;
      if v.is_empty() || v.len() > 256 || !v.bytes().all(|byte| byte.is_ascii_digit()) || v.as_bytes()[0] == b'0' {
        return Err(invalid());
      }
      Some(v.to_owned())
    }
  };
  if version.is_some() && skill_id.is_none() {
    return Err("version requires an exact skill id".into());
  }
  Ok(OwnerSkillSelection {
    visibility: visibility.to_owned(),
    skill_id: skill_id.map(str::to_owned),
    area,
    version,
  })
}

fn call_exact_owner_skill_source(
  session: &Mutex<SessionSlot>,
  context: &SnapshotContext,
  arguments: &Value,
  _selector: Option<&Path>,
) -> StdResult<Value, String> {
  let mut active = session
    .lock()
    .map_err(|error| format!("Vault MCP session lock poisoned: {error}"))?;
  let snapshot = pin_snapshot(
    &mut active,
    context,
    "The active snapshot has no pristine source tree for owner skill delivery.",
  )?;
  let expected = arguments
    .get("expected_snapshot_commit")
    .and_then(Value::as_str)
    .ok_or_else(|| "owner skill exact_source requires expected_snapshot_commit from owner_skills_select".to_owned())?;
  if expected != snapshot.commit {
    return Err("The active snapshot changed after selection; select again.".into());
  }
  let identifier = arguments
    .get("identifier")
    .and_then(Value::as_str)
    .ok_or_else(|| "exact_source requires an entry path from owner_skills_select".to_owned())?;
  let visibility = owner_skill_visibility(identifier)
    .ok_or_else(|| "requested path is not an internal or private skill".to_owned())?;
  super::snapshot::validate_vault_path(identifier).map_err(|error| error.web_message())?;
  let selection = super::skills::select_owner_summaries(
    &snapshot.source_root,
    &snapshot.commit,
    visibility,
    None,
    Some(identifier),
    None,
    None,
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
    return Err("requested path is not an active owner skill".into());
  }
  let result = read_exact_source_snapshot(&snapshot, arguments);
  drop(active);
  result
}

struct SkillSelection {
  skill_id: Option<String>,
  area: Option<String>,
  version: Option<String>,
}

fn parse_skill_selection_id(arguments: Option<&Value>) -> StdResult<SkillSelection, String> {
  let invalid = || {
    "skills_select accepts only a valid exact id, optional version, and optional area; visibility is fixed to public"
      .to_owned()
  };
  let selection = if let Some(arguments) = arguments {
    let object = arguments.as_object().ok_or_else(invalid)?;
    if object
      .keys()
      .any(|key| !matches!(key.as_str(), "id" | "version" | "area"))
    {
      return Err(invalid());
    }
    let skill_id = match object.get("id") {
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
          })
          || id.strip_prefix("rule-").is_some_and(|suffix| {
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
        Some(id.to_owned())
      }
    };
    let version = match object.get("version") {
      None => None,
      Some(value) => {
        let v = value.as_str().ok_or_else(invalid)?;
        if v.is_empty() || v.len() > 256 || !v.bytes().all(|byte| byte.is_ascii_digit()) || v.as_bytes()[0] == b'0' {
          return Err(invalid());
        }
        Some(v.to_owned())
      }
    };
    let area = match object.get("area") {
      None => None,
      Some(value) => {
        let a = value.as_str().ok_or_else(invalid)?;
        if !matches!(a, "skills" | "rules" | "memory") {
          return Err(invalid());
        }
        Some(a.to_owned())
      }
    };
    SkillSelection {
      skill_id,
      area,
      version,
    }
  } else {
    SkillSelection {
      skill_id: None,
      area: None,
      version: None,
    }
  };
  if selection.version.is_some() && selection.skill_id.is_none() {
    return Err("version requires an exact skill id".into());
  }
  Ok(selection)
}

fn is_rule_path(identifier: &str) -> bool {
  matches!(identifier.split('/').next(), Some("public" | "internal" | "private"))
    && identifier.split('/').nth(1) == Some("rules")
}

fn is_exact_source_path(identifier: &str) -> bool {
  is_rule_path(identifier) || is_public_skill_path(identifier) || is_owner_skill_path(identifier)
}

fn is_public_skill_path(identifier: &str) -> bool {
  identifier.split('/').next() == Some("public") && identifier.split('/').nth(1) == Some("skills")
}

fn is_owner_skill_path(identifier: &str) -> bool {
  owner_skill_visibility(identifier).is_some()
}

fn owner_skill_visibility(identifier: &str) -> Option<&'static str> {
  match (identifier.split('/').next(), identifier.split('/').nth(1)) {
    (Some("internal"), Some("skills")) => Some("internal"),
    (Some("private"), Some("skills")) => Some("private"),
    _ => None,
  }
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
    .call_tool(name, arguments)
    .map_err(|error| error.web_message());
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
      .call_tool(name, arguments)
      .map_err(|error| error.web_message());
  }
  result
}

fn connect_to_snapshot(snapshot: &ResolvedSnapshot) -> StdResult<McpSession, String> {
  if snapshot.current_commit().as_deref() != Some(snapshot.commit.as_str()) {
    return Err("stale snapshot: the pinned vault snapshot is no longer available".into());
  }
  McpSession::connect(&snapshot.launcher).map_err(|error| error.web_message())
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
    std::os::unix::{
      ffi::OsStringExt,
      fs::symlink,
    },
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

  #[test]
  fn generated_stdio_client_bounds_lines_and_decodes_non_utf8_socket_paths() {
    let base = temp_dir().join(format!("broker client bounds {}", id()));
    create_dir_all(&base).expect("create broker client fixture");
    let client = base.join("mcp-client");
    let socket = base.join(std::ffi::OsString::from_vec(b"socket-\xff".to_vec()));
    write_client(&client, &socket).expect("write generated stdio client");
    let mut child = Command::new(&client)
      .env(configuration::env_key("MCP_CONNECT_TIMEOUT"), "0")
      .stdin(Stdio::piped())
      .stdout(Stdio::null())
      .stderr(Stdio::piped())
      .spawn()
      .expect("start generated stdio client");
    child
      .stdin
      .take()
      .expect("client stdin")
      .write_all(&vec![b'x'; MAX_REQUEST_BYTES + 1])
      .expect("write oversized request");
    let output = child.wait_with_output().expect("wait for bounded client");
    assert!(!output.status.success(), "oversized input exits without forwarding");
    let stderr = String::from_utf8_lossy(&output.stderr);
    assert!(
      stderr.contains("MCP request exceeded the maximum size"),
      "client diagnostic: {stderr}"
    );
    assert!(
      !stderr.contains("UnicodeDecodeError"),
      "non-UTF-8 socket paths use filesystem decoding"
    );
    remove_dir_all(base).expect("remove broker client fixture");
  }

  #[tokio::test]
  async fn generated_stdio_client_presents_the_env_token_on_every_request() {
    let base = temp_dir().join(format!("broker client token {}", id()));
    create_dir_all(&base).expect("create broker client fixture");
    let client = base.join("mcp-client");
    let socket = base.join("broker.sock");
    write_client(&client, &socket).expect("write generated stdio client");
    let listener = UnixListener::bind(&socket).expect("bind fixture socket");

    // With the installer-injected variable, the request carries the credential.
    let mut child = Command::new(&client)
      .env(configuration::env_key("TOKEN"), "v1.fixture.opaque")
      .env(configuration::env_key("MCP_CONNECT_TIMEOUT"), "10")
      .stdin(Stdio::piped())
      .stdout(Stdio::piped())
      .stderr(Stdio::piped())
      .spawn()
      .expect("start generated stdio client");
    child
      .stdin
      .take()
      .expect("client stdin")
      .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"tools/list\"}\n")
      .expect("write request");
    let (stream, _) = listener.accept().await.expect("accept client connection");
    let (reader, mut writer) = split(stream);
    let mut line = String::new();
    tokio::io::BufReader::new(reader)
      .read_line(&mut line)
      .await
      .expect("read forwarded request");
    assert!(
      line.contains("Bearer v1.fixture.opaque"),
      "forwarded request carries the injected credential: {line}"
    );
    assert!(
      line.contains("tools/list"),
      "forwarded request keeps the method: {line}"
    );
    writer
      .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"result\":{}}\n")
      .await
      .expect("write reply");
    writer.flush().await.expect("flush reply");
    let output = child.wait_with_output().expect("wait for client");
    assert!(output.status.success(), "credentialed client exits cleanly");

    // Without it, nothing is invented — the request goes out unchanged.
    let mut plain = Command::new(&client)
      .env_remove(configuration::env_key("TOKEN"))
      .env(configuration::env_key("MCP_CONNECT_TIMEOUT"), "10")
      .stdin(Stdio::piped())
      .stdout(Stdio::piped())
      .stderr(Stdio::piped())
      .spawn()
      .expect("start generated stdio client without a token");
    plain
      .stdin
      .take()
      .expect("client stdin")
      .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":2,\"method\":\"tools/list\"}\n")
      .expect("write request");
    let (stream, _) = listener.accept().await.expect("accept uncredentialed connection");
    let (reader, mut writer) = split(stream);
    let mut line = String::new();
    tokio::io::BufReader::new(reader)
      .read_line(&mut line)
      .await
      .expect("read forwarded request");
    assert!(
      !line.contains("authorization"),
      "no credential is invented without the variable: {line}"
    );
    writer
      .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":2,\"result\":{}}\n")
      .await
      .expect("write reply");
    writer.flush().await.expect("flush reply");
    let output = plain.wait_with_output().expect("wait for client");
    assert!(output.status.success(), "uncredentialed client exits cleanly");
    remove_dir_all(base).expect("remove broker client fixture");
  }

  #[test]
  fn owner_socket_requests_are_token_gated_like_the_http_api() {
    let base = temp_dir().join(format!("owner credential gate {}", id()));
    create_dir_all(&base).expect("create gate fixture");
    let tokens = api::tokens::TokenStore::at(base.join("tokens.json"));
    let request = json!({"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}});

    assert_eq!(
      authorize_owner_request(&request, &tokens),
      Err("MCP credential required"),
      "an absent credential is refused"
    );
    let malformed = json!({
      "jsonrpc":"2.0","id":1,"method":"tools/list","authorization":"Basic abc"
    });
    assert_eq!(
      authorize_owner_request(&malformed, &tokens),
      Err("MCP credential required"),
      "only Bearer credentials are accepted"
    );
    let unknown = json!({
      "jsonrpc":"2.0","id":1,"method":"tools/list","authorization":"Bearer v1.dead.beef"
    });
    assert_eq!(
      authorize_owner_request(&unknown, &tokens),
      Err("invalid or expired MCP credential"),
      "an unverifiable credential is refused"
    );

    // The §4.2 default tool grant clears the gate — installed clients work.
    let tool = tokens
      .mint(
        "gate-tool",
        "read:public,read:internal,write:internal"
          .parse::<api::Scopes>()
          .expect("parse tool scopes"),
      )
      .expect("mint tool token");
    let credentialed = json!({
      "jsonrpc":"2.0","id":1,"method":"tools/list",
      "authorization": format!("Bearer {}", tool.opaque)
    });
    assert_eq!(
      authorize_owner_request(&credentialed, &tokens),
      Ok(()),
      "the installed tool credential is authorized"
    );

    // A public-only token authenticates but is gated: the owner session
    // serves internal entries, so `authz::gate` refuses before dispatch.
    let public = tokens
      .mint("gate-public", api::Scopes::anonymous())
      .expect("mint public token");
    let restricted = json!({
      "jsonrpc":"2.0","id":1,"method":"tools/list",
      "authorization": format!("Bearer {}", public.opaque)
    });
    assert_eq!(
      authorize_owner_request(&restricted, &tokens),
      Err("credential does not grant access to this vault"),
      "the same gate the HTTP API applies also applies here"
    );
    remove_dir_all(base).expect("remove gate fixture");
  }

  #[test]
  fn agent_secret_resolves_to_an_agent_principal_not_a_gateway_one() {
    let base = temp_dir().join(format!("agent principal {}", id()));
    create_dir_all(&base).expect("create principal fixture");
    let tokens = api::tokens::TokenStore::at(base.join("tokens.json"));
    let agents = api::agents::AgentStore::at(base.join("agents.json"));
    let tool = tokens
      .mint(
        "gate-tool",
        "read:public,read:internal,write:internal"
          .parse::<api::Scopes>()
          .expect("parse tool scopes"),
      )
      .expect("mint tool token");
    let public = tokens
      .mint("gate-public", api::Scopes::anonymous())
      .expect("mint public token");
    let minted = agents
      .create(
        "researcher",
        api::agents::AgentMode::ProposeOnly,
        vec![api::Visibility::Internal],
        vec!["memory".to_owned()],
      )
      .expect("create agent");
    let bearer =
      |opaque: &str| json!({"jsonrpc":"2.0","id":1,"method":"tools/list","authorization":format!("Bearer {opaque}")});

    // Gateway tokens keep their §4.2 meaning.
    assert!(matches!(
      resolve_broker_principal(&bearer(&tool.opaque), Some(&tokens), Some(&agents)),
      Ok(BrokerPrincipal::Gateway)
    ));
    // An under-privileged gateway token is refused by the gate, never
    // re-tried as an agent secret.
    assert!(matches!(
      resolve_broker_principal(&bearer(&public.opaque), Some(&tokens), Some(&agents)),
      Err("credential does not grant access to this vault")
    ));
    // The agent secret binds the request to that agent's identity.
    match resolve_broker_principal(&bearer(&minted.secret_opaque), Some(&tokens), Some(&agents)) {
      Ok(BrokerPrincipal::Agent(identity)) => {
        assert_eq!(identity.id, minted.id);
        assert_eq!(identity.name, "researcher");
        assert!(identity.may_propose(api::Visibility::Internal, "memory"));
        assert!(!identity.may_propose(api::Visibility::Private, "memory"));
      }
      Ok(BrokerPrincipal::Gateway) => panic!("agent secret must not resolve as a gateway token"),
      Err(message) => panic!("agent secret must authenticate, was refused: {message}"),
    }
    // Unknown credentials fail identically whatever store they miss.
    assert!(matches!(
      resolve_broker_principal(&bearer("v1.dead.beef"), Some(&tokens), Some(&agents)),
      Err("invalid or expired MCP credential")
    ));
    assert!(matches!(
      resolve_broker_principal(
        &json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}),
        Some(&tokens),
        Some(&agents)
      ),
      Err("MCP credential required")
    ));
    // With no stores configured the gate stays off, as before §8.
    assert!(matches!(
      resolve_broker_principal(&json!({"jsonrpc":"2.0","id":1,"method":"tools/list"}), None, None),
      Ok(BrokerPrincipal::Gateway)
    ));
    // With only an agent store configured, the secret still binds.
    assert!(matches!(
      resolve_broker_principal(&bearer(&minted.secret_opaque), None, Some(&agents)),
      Ok(BrokerPrincipal::Agent(_))
    ));
    // Revocation takes effect on the next request.
    assert!(agents.revoke(&minted.id).expect("revoke agent"));
    assert!(matches!(
      resolve_broker_principal(&bearer(&minted.secret_opaque), Some(&tokens), Some(&agents)),
      Err("invalid or expired MCP credential")
    ));
    remove_dir_all(base).expect("remove principal fixture");
  }

  #[test]
  fn agent_requests_are_confined_to_proposals_and_filtered_reads() {
    let identity = api::agents::AgentIdentity {
      id: "agent-test".to_owned(),
      name: "researcher".to_owned(),
      mode: api::agents::AgentMode::ProposeOnly,
      visibilities: vec![api::Visibility::Internal],
      areas: vec!["memory".to_owned()],
    };
    let mut access = BrokerAccess::owner_vault(Arc::new(Mutex::new(SessionSlot::empty())));
    access.agent = Some(identity);
    let names: Vec<String> = access
      .tool_list()
      .as_array()
      .expect("tool list is an array")
      .iter()
      .filter_map(|tool| tool.get("name").and_then(Value::as_str).map(ToOwned::to_owned))
      .collect();
    assert_eq!(
      names,
      ["propose_note", "proposal_list", "proposal_show", "bm_search", "bm_read"]
    );

    let call = |name: &str| json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":name,"arguments":{}}});
    for method in ["initialize", "ping", "tools/list"] {
      assert!(
        access
          .authorize_request(method, &json!({"method": method}), None)
          .is_ok(),
        "{method} stays available to agents"
      );
    }
    for name in ["propose_note", "proposal_list", "proposal_show", "bm_search", "bm_read"] {
      assert!(
        access.authorize_request("tools/call", &call(name), None).is_ok(),
        "{name} stays available to agents"
      );
    }
    for name in ["rules_select", "skills_select", "proposal_approve", "proposal_reject"] {
      assert!(
        access.authorize_request("tools/call", &call(name), None).is_err(),
        "{name} is denied to agents"
      );
    }
    assert!(
      access
        .authorize_request("resources/read", &json!({"params":{"uri":"x"}}), None)
        .is_err()
    );
    assert!(access.authorize_request("skills/list", &json!({}), None).is_err());

    // Gateway requests never see the proposal tools.
    let gateway = BrokerAccess::owner_vault(Arc::new(Mutex::new(SessionSlot::empty())));
    let gateway_names = gateway.tool_list().to_string();
    assert!(
      !gateway_names.contains("propose_note"),
      "owner tool list stays read-only: {gateway_names}"
    );
  }

  fn proposal_tool_entry(visibility: &str, entry_id: &str, title: &str, body: &str) -> String {
    format!(
      "---\nid: fact-{entry_id}\ntype: fact\ntitle: {title}\ncreated: 2026-12-31\nmodified: 2026-12-31\nauthor: manual\nsource_tool: manual\nvisibility: {visibility}\nlifecycle: active\ntags: []\n---\n\n{body}\n"
    )
  }

  fn run_git_in(dir: &Path, args: &[&str]) -> String {
    let output = std::process::Command::new("git")
      .arg("-C")
      .arg(dir)
      .args(args)
      .output()
      .expect("git runs");
    assert!(
      output.status.success(),
      "git {args:?} failed: {}",
      String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
  }

  /// A temp git vault (one seeded internal entry) plus its config
  /// dir, bound to a proposal service. Returns `(base, vault, head)`.
  fn proposal_tool_fixture(tag: &str) -> (PathBuf, PathBuf, String, ProposalService) {
    let base = temp_dir().join(format!("vault-broker-proposals-{tag}-{}", id()));
    let _ = remove_dir_all(&base);
    let vault = base.join("vault");
    let config_dir = base.join("config");
    create_dir_all(vault.join("internal/memory/facts")).expect("vault dirs");
    create_dir_all(&config_dir).expect("config dir");
    let config = config_dir.join("config.toml");
    std::fs::write(&config, "default = 'test'\n").expect("config");
    run_git_in(&vault, &["init", "-q"]);
    run_git_in(&vault, &["config", "user.name", "Owner"]);
    run_git_in(&vault, &["config", "user.email", "owner@localhost"]);
    std::fs::write(
      vault.join("internal/memory/facts/existing.md"),
      proposal_tool_entry("internal", "existing", "Existing", "V1 body"),
    )
    .expect("seed entry");
    run_git_in(&vault, &["add", "--", "."]);
    run_git_in(&vault, &["commit", "-q", "-m", "seed"]);
    let head = run_git_in(&vault, &["rev-parse", "HEAD"]);
    (base, vault.clone(), head, ProposalService::new(vault, Some(config)))
  }

  fn proposal_tool_agent(agent_id: &str, name: &str, mode: api::agents::AgentMode) -> api::agents::AgentIdentity {
    api::agents::AgentIdentity {
      id: agent_id.to_owned(),
      name: name.to_owned(),
      mode,
      visibilities: vec![api::Visibility::Internal],
      areas: vec!["memory".to_owned()],
    }
  }

  async fn call_proposal_tool(
    service: &ProposalService,
    identity: &api::agents::AgentIdentity,
    name: &str,
    arguments: Value,
  ) -> StdResult<Value, String> {
    dispatch_proposal_tool(json!({"name": name, "arguments": arguments}), identity, Some(service)).await
  }

  #[tokio::test]
  async fn proposal_tools_submit_and_show_for_the_calling_agent() {
    let (base, vault, head_before, service) = proposal_tool_fixture("show");
    let researcher = proposal_tool_agent("agent-a", "researcher", api::agents::AgentMode::ProposeOnly);
    let other = proposal_tool_agent("agent-b", "other", api::agents::AgentMode::ProposeOnly);

    let submitted = call_proposal_tool(
      &service,
      &researcher,
      "propose_note",
      json!({
        "target_path": "internal/memory/facts/mcp-note.md",
        "content": proposal_tool_entry("internal", "mcp-note", "Mcp Note", "PROPOSED via MCP"),
        "idempotency_key": "mcp-1",
        "session_label": "s-mcp",
      }),
    )
    .await
    .expect("submit succeeds");
    let payload = &submitted["structuredContent"];
    assert_eq!(payload["status"], "pending");
    assert_eq!(payload["operation"], "create");
    assert_eq!(payload["target_path"], "internal/memory/facts/mcp-note.md");
    assert_eq!(payload["session_label"], "s-mcp");
    let proposal_id = payload["id"].as_str().expect("proposal id").to_owned();
    // Canonical vault untouched by submission.
    assert!(!vault.join("internal/memory/facts/mcp-note.md").exists());
    assert_eq!(run_git_in(&vault, &["rev-parse", "HEAD"]), head_before);

    // Idempotent retry returns the first record.
    let retried = call_proposal_tool(
      &service,
      &researcher,
      "propose_note",
      json!({
        "target_path": "internal/memory/facts/mcp-note.md",
        "content": proposal_tool_entry("internal", "mcp-note", "Mcp Note", "PROPOSED via MCP"),
        "idempotency_key": "mcp-1",
      }),
    )
    .await
    .expect("idempotent retry succeeds");
    assert_eq!(retried["structuredContent"]["id"], proposal_id);

    // Show is scoped to the owner: another agent's proposal does
    // not exist, and a pending own proposal carries its diff.
    let shown = call_proposal_tool(&service, &researcher, "proposal_show", json!({"id": proposal_id}))
      .await
      .expect("show succeeds");
    assert_eq!(shown["structuredContent"]["status"], "pending");
    let diff = shown["structuredContent"]["diff"]
      .as_str()
      .expect("pending show carries the diff");
    assert!(
      diff.contains("PROPOSED via MCP"),
      "diff shows the proposed body: {diff}"
    );
    let foreign = call_proposal_tool(&service, &other, "proposal_show", json!({"id": proposal_id})).await;
    assert_eq!(foreign.unwrap_err(), format!("no such proposal: {proposal_id}"));
    let missing = call_proposal_tool(&service, &researcher, "proposal_show", json!({"id": "deadbeef"})).await;
    assert_eq!(missing.unwrap_err(), "no such proposal: deadbeef");

    remove_dir_all(&base).expect("remove proposal tool fixture");
  }

  #[tokio::test]
  async fn proposal_list_and_denials_are_scoped_to_the_calling_agent() {
    let (base, _vault, _head, service) = proposal_tool_fixture("list");
    let researcher = proposal_tool_agent("agent-a", "researcher", api::agents::AgentMode::ProposeOnly);
    let other = proposal_tool_agent("agent-b", "other", api::agents::AgentMode::ProposeOnly);
    let reader = proposal_tool_agent("agent-c", "reader", api::agents::AgentMode::ReadOnly);
    let submitted = call_proposal_tool(
      &service,
      &researcher,
      "propose_note",
      json!({
        "target_path": "internal/memory/facts/mcp-note.md",
        "content": proposal_tool_entry("internal", "mcp-note", "Mcp Note", "PROPOSED via MCP"),
      }),
    )
    .await
    .expect("submit succeeds");
    let proposal_id = submitted["structuredContent"]["id"]
      .as_str()
      .expect("proposal id")
      .to_owned();

    // Listing is scoped to the calling agent, with a status filter.
    let mine = call_proposal_tool(&service, &researcher, "proposal_list", json!({}))
      .await
      .expect("list succeeds");
    let listed = mine["structuredContent"]["proposals"]
      .as_array()
      .expect("proposals array");
    assert_eq!(listed.len(), 1);
    assert_eq!(listed[0]["id"], proposal_id);
    let theirs = call_proposal_tool(&service, &other, "proposal_list", json!({}))
      .await
      .expect("other agent list succeeds");
    assert_eq!(
      theirs["structuredContent"]["proposals"]
        .as_array()
        .expect("proposals array")
        .len(),
      0
    );
    let approved = call_proposal_tool(&service, &researcher, "proposal_list", json!({"status": "approved"}))
      .await
      .expect("filtered list succeeds");
    assert_eq!(
      approved["structuredContent"]["proposals"]
        .as_array()
        .expect("proposals array")
        .len(),
      0
    );
    let bogus = call_proposal_tool(&service, &researcher, "proposal_list", json!({"status": "bogus"})).await;
    assert!(
      bogus.unwrap_err().starts_with("invalid params:"),
      "bogus status is a params error"
    );

    // Out-of-scope visibility: frontmatter matches the directory, so
    // the refusal is the agent's scope, not the schema.
    let denied = call_proposal_tool(
      &service,
      &researcher,
      "propose_note",
      json!({
        "target_path": "private/memory/facts/secret.md",
        "content": proposal_tool_entry("private", "secret-note", "Secret", "body"),
      }),
    )
    .await;
    assert!(
      denied.unwrap_err().contains("not authorized"),
      "out-of-scope submit is refused"
    );
    // Read-only agents submit nothing.
    let read_only = call_proposal_tool(
      &service,
      &reader,
      "propose_note",
      json!({
        "target_path": "internal/memory/facts/ro.md",
        "content": proposal_tool_entry("internal", "ro-note", "Ro", "body"),
      }),
    )
    .await;
    assert!(
      read_only.unwrap_err().contains("read-only agents cannot submit"),
      "read-only submit is refused"
    );
    // Malformed calls are params errors, not service errors.
    let malformed = call_proposal_tool(
      &service,
      &researcher,
      "propose_note",
      json!({"target_path": "internal/memory/facts/x.md"}),
    )
    .await;
    assert!(
      malformed.unwrap_err().starts_with("invalid params:"),
      "missing content is a params error"
    );
    // Without the service bound, proposal tools are unavailable.
    let unavailable =
      dispatch_proposal_tool(json!({"name": "proposal_list", "arguments": {}}), &researcher, None).await;
    assert_eq!(
      unavailable.unwrap_err(),
      "proposal service is unavailable on this connection"
    );

    remove_dir_all(&base).expect("remove proposal tool fixture");
  }

  fn agent_read_fixture() -> (PathBuf, PathBuf, PathBuf) {
    let (state_dir, launcher, _source) = temp_snapshot();
    let calls = state_dir.join("backend-calls.log");
    let quoted_calls = format!("'{}'", calls.display().to_string().replace('\'', "'\\''"));
    let script = r#"#!/bin/sh
calls=__CALLS_PATH__
while IFS= read -r line || [ -n "$line" ]; do
  printf '%s\n' "$line" >> "$calls"
  id=$(printf '%s' "$line" | grep -m 1 -o '"id":[0-9]*' | cut -d: -f2)
  [ -n "$id" ] || continue
  method=$(printf '%s' "$line" | grep -m 1 -o '"method":"[^"]*"' | cut -d'"' -f4)
  case "$method" in
    initialize) result='{"protocolVersion":"2024-11-05"}' ;;
    tools/list) result='{"tools":[{"name":"bm_search"},{"name":"bm_read"}]}' ;;
    tools/call)
      case "$line" in
        *'"name":"bm_search"'*)
          result='{"structuredContent":{"results":[{"file_path":"public/memory/one.md","snippet":"PUBLIC_SNIPPET"},{"file_path":"internal/memory/two.md","snippet":"INTERNAL_SNIPPET"},{"file_path":"private/memory/three.md","snippet":"PRIVATE_SNIPPET"}]},"content":[{"type":"text","text":"POISONED_CONTENT_CANARY"}]}'
          ;;
        *'"name":"bm_read"'*)
          identifier=$(printf '%s' "$line" | grep -m 1 -o '"identifier":"[^"]*"' | cut -d'"' -f4)
          result=$(printf '{"content":[{"type":"text","text":"BODY:%s"}]}' "$identifier")
          ;;
        *) result='{"isError":true,"content":[{"type":"text","text":"unknown tool"}]}' ;;
      esac
      ;;
    *) result='{}' ;;
  esac
  printf '{"jsonrpc":"2.0","id":%s,"result":%s}\n' "$id" "$result"
done
"#
      .replace("__CALLS_PATH__", &quoted_calls);
    fs::write(&launcher, script).expect("write agent-read backend fixture");
    set_permissions(&launcher, Permissions::from_mode(0o700)).expect("make agent-read backend executable");
    let pointer = state_dir.join("current-launcher");
    fs::write(&pointer, launcher.as_os_str().as_encoded_bytes()).expect("write active launcher pointer");
    (state_dir, pointer, calls)
  }

  fn search_result_paths(result: &Value) -> Vec<String> {
    result
      .pointer("/structuredContent/results")
      .and_then(Value::as_array)
      .expect("structured results")
      .iter()
      .filter_map(|entry| entry.get("file_path").and_then(Value::as_str).map(ToOwned::to_owned))
      .collect()
  }

  async fn agent_read_dispatch(
    session: &Arc<Mutex<SessionSlot>>,
    context: &SnapshotContext,
    params: Value,
    visibilities: Option<Vec<api::Visibility>>,
  ) -> StdResult<Value, String> {
    dispatch_tool_request(
      params,
      Arc::clone(session),
      context.clone(),
      None,
      None,
      None,
      (BrokerPolicy::OwnerVault, None, visibilities),
    )
    .await
  }

  #[tokio::test]
  async fn agent_search_and_read_are_filtered_to_the_allowlist() {
    let (state_dir, pointer, calls) = agent_read_fixture();
    let context = SnapshotContext::active_pointer(pointer);
    let session = Arc::new(Mutex::new(SessionSlot::empty()));
    let allowlist = || Some(vec![api::Visibility::Public, api::Visibility::Internal]);

    let search = agent_read_dispatch(
      &session,
      &context,
      json!({"name":"bm_search","arguments":{"query":"anything"}}),
      allowlist(),
    )
    .await
    .expect("agent search completes");
    assert_eq!(
      search_result_paths(&search),
      ["public/memory/one.md", "internal/memory/two.md"]
    );
    let wire = serde_json::to_string(&search).expect("encode agent search");
    assert!(
      !wire.contains("private/memory/three.md"),
      "private path filtered out: {wire}"
    );
    assert!(!wire.contains("PRIVATE_SNIPPET"), "private snippet filtered out");
    assert!(
      !wire.contains("POISONED_CONTENT_CANARY"),
      "backend content text rebuilt from filtered entries"
    );
    assert!(wire.contains("INTERNAL_SNIPPET"), "allowlisted snippet survives");

    // An out-of-allowlist read is refused before the backend is asked,
    // in the same words as a missing entry.
    let denied = agent_read_dispatch(
      &session,
      &context,
      json!({"name":"bm_read","arguments":{"identifier":"private/memory/three.md"}}),
      allowlist(),
    )
    .await
    .expect_err("out-of-allowlist read refused");
    assert_eq!(denied, "no such entry: private/memory/three.md");
    let recorded = fs::read_to_string(&calls).unwrap_or_default();
    assert!(
      !recorded.contains("\"bm_read\""),
      "denied read never reached the backend: {recorded}"
    );

    // An allowlisted read passes through untouched.
    let read = agent_read_dispatch(
      &session,
      &context,
      json!({"name":"bm_read","arguments":{"identifier":"internal/memory/two.md"}}),
      allowlist(),
    )
    .await
    .expect("allowlisted read completes");
    assert_eq!(
      read.pointer("/content/0/text").and_then(Value::as_str),
      Some("BODY:internal/memory/two.md")
    );

    // A non-band first segment is outside every allowlist.
    let weird = agent_read_dispatch(
      &session,
      &context,
      json!({"name":"bm_read","arguments":{"identifier":"elsewhere/memory/x.md"}}),
      Some(vec![api::Visibility::Public]),
    )
    .await
    .expect_err("non-band read refused");
    assert_eq!(weird, "no such entry: elsewhere/memory/x.md");

    // An empty allowlist reads nothing.
    let empty = agent_read_dispatch(
      &session,
      &context,
      json!({"name":"bm_search","arguments":{"query":"anything"}}),
      Some(Vec::new()),
    )
    .await
    .expect("empty-allowlist search completes");
    assert_eq!(search_result_paths(&empty), Vec::<String>::new());

    // The gateway (owner) connection keeps the unfiltered result.
    let owner = agent_read_dispatch(
      &session,
      &context,
      json!({"name":"bm_search","arguments":{"query":"anything"}}),
      None,
    )
    .await
    .expect("owner search completes");
    assert_eq!(search_result_paths(&owner).len(), 3);

    remove_dir_all(&state_dir).expect("remove agent-read fixture");
  }

  #[test]
  fn agent_search_filter_fails_closed_on_malformed_result_sets() {
    let visibilities = [api::Visibility::Internal];
    let entry = |path: &str| json!({"file_path": path, "snippet": "s"});
    let encode = |value: &Value| serde_json::to_string(value).expect("encode fixture");

    // Structured and content copies disagreeing must fail closed,
    // never silently prefer one side's leak.
    let conflicted = json!({
      "structuredContent": {"results": [entry("internal/memory/a.md")]},
      "content": [{"type": "text", "text": encode(&json!({"results": [entry("public/memory/b.md")]}))}],
    });
    assert!(filter_agent_search_result(&conflicted, &visibilities).is_err());

    // A content-only result set filters exactly like a structured one.
    let content_only = json!({
      "content": [{"type": "text", "text": encode(&json!({"results": [entry("internal/memory/a.md"), entry("private/memory/b.md")]}))}],
    });
    let filtered = filter_agent_search_result(&content_only, &visibilities).expect("content-only result filters");
    assert_eq!(search_result_paths(&filtered), ["internal/memory/a.md"]);

    // An entry without file_path cannot be classified: fail closed.
    let pathless = json!({"structuredContent": {"results": [{"snippet": "s"}]}});
    assert!(filter_agent_search_result(&pathless, &visibilities).is_err());

    // No structured entries anywhere: nothing to classify, fail closed.
    let bare = json!({"content": [{"type": "text", "text": "plain prose"}]});
    assert!(filter_agent_search_result(&bare, &visibilities).is_err());

    // The band is the first path segment, matched exactly.
    assert!(agent_path_visible("internal/memory/a.md", &visibilities));
    assert!(!agent_path_visible("private/memory/a.md", &visibilities));
    assert!(!agent_path_visible("memory/a.md", &visibilities));
    assert!(!agent_path_visible("INTERNAL/memory/a.md", &visibilities));
    assert!(!agent_path_visible("", &visibilities));
  }

  #[test]
  fn public_broker_path_separation_resolves_symlink_aliases_and_ancestors() {
    let base = temp_dir().join(format!("public broker path separation {}", id()));
    let input = base.join("runtime-input");
    create_dir_all(&input).expect("create runtime input");
    let alias = base.join("runtime-alias");
    symlink(&input, &alias).expect("create alias to runtime input");
    let broker_under_alias =
      canonicalize_with_missing_tail(&alias.join("broker-state")).expect("resolve missing broker path through alias");
    let canonical_input = canonicalize_with_missing_tail(&input).expect("canonicalize runtime input");
    assert!(broker_under_alias.starts_with(&canonical_input));
    assert!(canonical_input.starts_with(canonicalize_with_missing_tail(&input).unwrap()));
    assert!(
      canonicalize_broker_state_path(&alias).is_err(),
      "a symlinked broker root is rejected"
    );
    remove_dir_all(base).expect("remove path separation fixture");
  }

  #[tokio::test]
  async fn public_broker_deadline_bounds_a_slow_archive_verifier() {
    let fixture = verified_public_fixture();
    generate_fixture_manifest(&fixture).await;
    // Never executed on this path (the deadline fires during verification);
    // any existing executable satisfies the serving-path separation checks.
    let runtime_python = test_executable("sh");
    let slow_git_directory = fixture.root.join("slow-git-bin");
    create_dir(&slow_git_directory).expect("create slow Git adapter directory");
    let slow_git = slow_git_directory.join("git");
    let real_git_literal = fixture
      .runtime
      .git_executable
      .to_str()
      .expect("Git path is UTF-8")
      .replace('\'', "'\\''");
    write(
      &slow_git,
      format!("#!/bin/sh\nsleep 1\nexec '{real_git_literal}' \"$@\"\n"),
    )
    .expect("write bounded slow Git adapter");
    set_permissions(&slow_git, Permissions::from_mode(0o700)).expect("make slow Git adapter executable");
    let config_dir = fixture.root.join("operator config");
    create_dir_all(&config_dir).expect("create operator config directory");
    let public_memory_state = fixture.root.join("public memory state");
    create_dir_all(&public_memory_state).expect("create dedicated public memory state");
    let public_mirror = fixture.inputs.mirror_root.clone();
    let config = PublicMcpBrokerConfig {
      broker_state_dir: fixture.root.join("public broker state"),
      archive: super::super::public_generation::PublicArchiveSpec::explicit(
        fixture.inputs.repository.clone(),
        fixture.inputs.commit.clone(),
        fixture.inputs.vault_path.clone(),
        fixture.inputs.source_root.clone(),
        fixture.inputs.mirror_root.clone(),
        fixture.inputs.manifest.clone(),
      )
      .expect("explicit archive fixture"),
      verifier: super::super::public_generation::PublicVerifierRuntime::explicit(
        repository_root(),
        slow_git,
        fixture.runtime.home.clone(),
        Duration::from_secs(5),
      )
      .expect("explicit verifier fixture"),
      serving: super::super::public_session_config::PublicServingRuntimePaths {
        resource_root: repository_root(),
        runtime_python,
        unshare: test_executable("unshare"),
        bubblewrap: test_executable("bwrap"),
        basic_memory: test_executable("git"),
        model_cache: fixture.root.join("model cache"),
        mount_executable: fixture.runtime.git_executable.clone(),
        umount_executable: fixture.runtime.git_executable.clone(),
        closure_manifest: fixture.inputs.manifest.clone(),
        public_mirror,
        state_root: public_memory_state,
        config_path: config_dir.join("public-runtime.json"),
      },
      deadline: Instant::now() + Duration::from_millis(500),
    };
    let Err(error) = PublicMcpBroker::start(config).await else {
      panic!("slow verifier exceeded the operator deadline without an error");
    };
    assert!(
      error.message().contains("deadline elapsed during archive verification"),
      "deadline error: {}",
      error.message()
    );
    assert!(
      !fixture.root.join("public broker state/public-mcp-client").exists(),
      "verification timeout precedes endpoint publication"
    );
  }

  #[test]
  fn public_broker_accept_loop_has_a_fixed_concurrency_limit() {
    assert!(public_connection_capacity(0));
    assert!(public_connection_capacity(MAX_PUBLIC_CONNECTIONS - 1));
    assert!(!public_connection_capacity(MAX_PUBLIC_CONNECTIONS));
    assert!(!public_connection_capacity(MAX_PUBLIC_CONNECTIONS + 1));
  }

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
        tokens: None,
        agents: None,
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
        .map_err(|error| format!("verified public generation became stale or could not be revalidated: {error}"))?;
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
        .is_none_or(|name| !name.starts_with(configuration::MEMORY_PREFIX))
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
      .git_executable
      .metadata()
      .is_ok_and(|metadata| metadata.permissions().mode() & 0o111 != 0)
    {
      return Err("trusted public Git executable must be executable".into());
    }
    Ok(())
  }

  async fn run_public_verifier(
    inputs: &TrustedPublicInputs,
    runtime: &TrustedVerifierRuntime,
    manifest_mode: &str,
  ) -> StdResult<VerifierOutput, String> {
    let output = run_verifier_process(inputs, runtime, manifest_mode).await?;
    if output.stdout.truncated || output.stderr.truncated {
      return Err("test verifier output exceeded its capture limit".into());
    }
    Ok(output)
  }

  async fn run_verifier_process(
    inputs: &TrustedPublicInputs,
    runtime: &TrustedVerifierRuntime,
    manifest_mode: &str,
  ) -> StdResult<VerifierOutput, String> {
    if !matches!(manifest_mode, "--manifest-out" | "--verify-manifest") {
      return Err("unsupported public manifest verifier mode".into());
    }
    let (verifier_program, verifier_prefix) = super::super::public_generation::resolve_verifier_command()?;
    let git_directory = runtime
      .git_executable
      .parent()
      .ok_or_else(|| "trusted Git executable has no parent directory".to_owned())?;
    let mut command = TokioCommand::new(verifier_program);
    command
      .env_clear()
      .env("PATH", git_directory)
      .env("HOME", &runtime.home)
      .env("GIT_NO_REPLACE_OBJECTS", "1")
      .env("GIT_TERMINAL_PROMPT", "0")
      .env("GIT_NO_LAZY_FETCH", "1")
      .env("GIT_ALLOW_PROTOCOL", "")
      .current_dir(&inputs.repository)
      .args(&verifier_prefix)
      .arg(&inputs.repository)
      .arg(&inputs.commit)
      .arg(&inputs.vault_path)
      .arg(&inputs.source_root)
      .arg(&inputs.mirror_root)
      .arg("--public-paths")
      .arg(crate::vault::public_generation::write_public_pathfile(
        &inputs.repository,
        &inputs.commit,
        &inputs.vault_path,
        &runtime.git_executable,
      )?)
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
    fs::write(
      private_path,
      b"---\nid: hidden-private\ntype: note\nvisibility: private\n---\n\nprivate corpus fixture\n",
    )
    .expect("write private Git entry");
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
    let generation = state_dir.join(format!("{}verified", configuration::MEMORY_PREFIX));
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
    env::split_paths(&configuration::external_os("PATH").expect("test PATH is set"))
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

    let generation = fixture
      .inputs
      .state_dir
      .join(format!("{}refreshed", configuration::MEMORY_PREFIX));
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
    // Keep the verifier's isolated home empty: install the role beside it in
    // the fixture root, never inside the home itself.
    let role_directory = runtime
      .home
      .parent()
      .expect("fixture root above the verifier home")
      .join(format!("mcp-generation-{label}"));
    fs::create_dir_all(&role_directory).expect("create MCP generation role directory");
    let role = role_directory.join("mcp-generation");
    let source = super::super::process_entry::locate_sibling_bin("supervisor-fixtures").expect("locate fixtures bin");
    fs::hard_link(&source, &role)
      .or_else(|_| fs::copy(&source, &role).map(|_| ()))
      .expect("install MCP generation role");
    let mut command = Command::new(&role);
    command.arg(label).arg(calls_path).current_dir(&runtime.home);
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
          "params":{"name":"skills_select","arguments":{}}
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
  async fn verified_public_generation_checks_batched_captured_bytes() {
    let fixture = verified_public_fixture();
    generate_fixture_manifest(&fixture).await;
    let verified = construct_verified_public_generation(&fixture.inputs, &fixture.runtime)
      .await
      .expect("construct public generation");
    let entry = ("skills/check-email.md".to_owned(), fixture.public_source.clone());
    verified
      .archive
      .verify_public_entries(std::slice::from_ref(&entry))
      .await
      .expect("valid public batch");
    assert!(
      verified
        .archive
        .verify_public_entries(&[(entry.0.clone(), b"changed".to_vec())])
        .await
        .is_err()
    );
    assert!(
      verified
        .archive
        .verify_public_entries(&[entry.clone(), entry])
        .await
        .is_err()
    );
    assert!(
      verified
        .archive
        .verify_public_entries(&[("../private.md".into(), Vec::new())])
        .await
        .is_err()
    );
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
  async fn public_search_rebuilds_results_from_verified_source_paths_only() {
    let fixture = verified_public_fixture();
    generate_fixture_manifest(&fixture).await;
    let verified = construct_verified_public_generation(&fixture.inputs, &fixture.runtime)
      .await
      .expect("trusted inputs construct the verified archive");
    let raw = json!({
      "content":[{"type":"text","text":"PRIVATE_CANARY_FROM_UNTRUSTED_SNIPPET"}],
      "structuredContent":{"results":[{
        "file_path":"public/skills/check-email.md",
        "snippet":"PRIVATE_CANARY_FROM_UNTRUSTED_METADATA",
        "score":0.99
      }]}
    });
    let sanitized = sanitize_public_search_result(
      &raw,
      verified.snapshot.explicit_snapshot.as_ref().unwrap(),
      &verified.archive,
    )
    .await
    .expect("verified paths produce a sanitized result");
    let wire = serde_json::to_string(&sanitized).expect("serialize sanitized search response");
    assert!(wire.contains("public/skills/check-email.md"));
    assert!(wire.contains("Read the verified public workflow."));
    assert!(!wire.contains("PRIVATE_CANARY_FROM_UNTRUSTED"));
    assert!(!wire.contains("0.99"), "raw search metadata is discarded");

    let private_path = json!({"structuredContent":{"results":[{"file_path":"private/memory/canary.md"}]}});
    assert!(
      sanitize_public_search_result(
        &private_path,
        verified.snapshot.explicit_snapshot.as_ref().expect("verified snapshot"),
        &verified.archive,
      )
      .await
      .is_err()
    );

    let traversal = json!({"structuredContent":{"results":[{"file_path":"public/../private/canary.md"}]}});
    assert!(
      sanitize_public_search_result(
        &traversal,
        verified.snapshot.explicit_snapshot.as_ref().expect("verified snapshot"),
        &verified.archive,
      )
      .await
      .is_err()
    );

    let conflicting = json!({
      "structuredContent":{"results":[{"file_path":"public/skills/check-email.md"}]},
      "content":[{"type":"text","text":"{\"results\":[{\"file_path\":\"private/memory/canary.md\"}]}"}]
    });
    assert!(
      sanitize_public_search_result(
        &conflicting,
        verified.snapshot.explicit_snapshot.as_ref().expect("verified snapshot"),
        &verified.archive,
      )
      .await
      .is_err()
    );

    let too_many = json!({"structuredContent":{"results":(0..=MAX_PUBLIC_SEARCH_RESULTS)
      .map(|index| json!({"file_path":format!("public/memory/{index}.md")}))
      .collect::<Vec<_>>()
    }});
    assert!(
      sanitize_public_search_result(
        &too_many,
        verified.snapshot.explicit_snapshot.as_ref().expect("verified snapshot"),
        &verified.archive,
      )
      .await
      .is_err()
    );
  }

  #[tokio::test]
  #[expect(
    clippy::too_many_lines,
    reason = "Exercise the complete verified rule read and teardown flow"
  )]
  async fn public_rule_exact_read_is_pinned_and_manifest_verified() {
    let mut fixture = verified_public_fixture();
    let rule_path = "public/rules/synthetic.md";
    let rule = b"---\nid: rule-synthetic\ntype: rule\nvisibility: public\n---\nSynthetic public rule.\n";
    for root in [
      fixture.inputs.repository.join("vault"),
      fixture.inputs.source_root.clone(),
      fixture.inputs.mirror_root.clone(),
    ] {
      let path = root.join(rule_path);
      fs::create_dir_all(path.parent().expect("rule parent")).expect("create rule directory");
      fs::write(path, rule).expect("write synthetic public rule");
    }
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
        "user.name=Fixture",
        "-c",
        "user.email=fixture@example.invalid",
        "commit",
        "-qm",
        "add rule",
      ],
    );
    let output = Command::new(&fixture.runtime.git_executable)
      .arg("-C")
      .arg(&fixture.inputs.repository)
      .args(["rev-parse", "HEAD"])
      .output()
      .expect("read rule commit");
    assert!(output.status.success());
    fixture.inputs.commit = String::from_utf8(output.stdout)
      .expect("UTF-8 commit")
      .trim()
      .to_owned();
    fs::write(
      fixture.inputs.generation.join("snapshot.commit"),
      &fixture.inputs.commit,
    )
    .expect("update commit marker");
    generate_fixture_manifest(&fixture).await;
    let verified = construct_verified_public_generation(&fixture.inputs, &fixture.runtime)
      .await
      .expect("verify rule generation");
    let (inputs, client_root, _) = super::super::public_session_client::synthetic_test_fixture();
    let client_rule = client_root.join("generation with spaces/library").join(rule_path);
    fs::create_dir_all(client_rule.parent().expect("client rule parent")).expect("create client rule directory");
    fs::write(client_rule, rule).expect("write client rule");
    let client =
      PublicMcpSession::start(inputs, Instant::now() + Duration::from_secs(10)).expect("start public client");
    let access = BrokerAccess::public_only(verified.archive.clone(), verified.snapshot.clone()).expect("public access");
    let generation = Arc::clone(access.public_generation.as_ref().expect("public generation"));
    {
      let generation_state = generation.lock().await;
      let mut slot = generation_state.session.lock().expect("public slot");
      slot.client = Some(PublicSessionProcess::Ready(client));
      slot.rule_catalog = Some(Arc::new(vec![json!({
        "id":"rule-synthetic",
        "path":"public/rules/synthetic.md",
        "summary":"Synthetic public rule",
        "source":"!",
        "active":true,
        "scope":{},
        "mapped_project":null
      })]));
    }

    let selection = dispatch_with_snapshot_context(
      json!({
        "jsonrpc":"2.0",
        "id":40,
        "method":"tools/call",
        "params":{"name":"rules_select","arguments":{"project":configuration::APP_SLUG}}
      }),
      access.clone(),
      verified.snapshot.clone(),
      None,
      None,
      None,
    )
    .await
    .expect("public rule selection returns a JSON-RPC response");
    assert_eq!(selection.pointer("/error/code").and_then(Value::as_i64), Some(-32001));
    assert_eq!(
      selection.pointer("/error/message").and_then(Value::as_str),
      Some("public rule summaries could not be verified")
    );

    for (id, expected, succeeds) in [
      (1, Some(fixture.inputs.commit.as_str()), true),
      (2, Some("stale"), false),
      (3, None, false),
    ] {
      let mut arguments = json!({"identifier":rule_path,"exact_source":true});
      if let Some(expected) = expected {
        arguments["expected_snapshot_commit"] = json!(expected);
      }
      let response = dispatch_with_snapshot_context(
        json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{"name":"bm_read","arguments":arguments}}),
        access.clone(),
        verified.snapshot.clone(),
        None,
        None,
        None,
      )
      .await
      .expect("rule response");
      if succeeds {
        assert_eq!(
          response.pointer("/result/content/0/text").and_then(Value::as_str),
          Some(std::str::from_utf8(rule).expect("UTF-8 rule"))
        );
        assert_eq!(
          response
            .pointer("/result/structuredContent/snapshot_commit")
            .and_then(Value::as_str),
          Some(fixture.inputs.commit.as_str())
        );
      } else {
        assert!(
          response.get("error").is_some(),
          "unpinned or stale read must fail: {response}"
        );
      }
    }
    let denied = dispatch_with_snapshot_context(
      json!({"jsonrpc":"2.0","id":30,"method":"tools/call","params":{"name":"bm_read","arguments":{
        "identifier":"public/skills/check-email.md","exact_source":true,"expected_snapshot_commit":fixture.inputs.commit
      }}}),
      access.clone(),
      verified.snapshot.clone(),
      None,
      None,
      None,
    )
    .await
    .expect("skill read response");
    assert!(
      denied.get("error").is_some(),
      "skill reads require an installed catalog"
    );
    let traversal = dispatch_with_snapshot_context(
      json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"bm_read","arguments":{
        "identifier":"public/rules/../skills/check-email.md",
        "exact_source":true,
        "expected_snapshot_commit":fixture.inputs.commit
      }}}),
      access.clone(),
      verified.snapshot.clone(),
      None,
      None,
      None,
    )
    .await
    .expect("traversal response");
    assert!(
      traversal.get("error").is_some(),
      "rule paths cannot escape their directory"
    );
    let session = Arc::clone(&generation.lock().await.session);
    wait_and_retire_public_session(session, Instant::now() + Duration::from_secs(10))
      .await
      .expect("confirm synthetic client teardown");
    fs::remove_dir_all(client_root).expect("remove synthetic client fixture");
  }

  #[tokio::test]
  #[expect(
    clippy::too_many_lines,
    reason = "Exercise the full public MCP sanitization and teardown flow"
  )]
  async fn public_mcp_stream_sanitizes_basic_memory_public_paths() {
    let fixture = verified_public_fixture();
    generate_fixture_manifest(&fixture).await;
    let verified = construct_verified_public_generation(&fixture.inputs, &fixture.runtime)
      .await
      .expect("trusted inputs construct the verified archive");
    let (inputs, client_root, calls) = super::super::public_session_client::synthetic_test_fixture();
    let client = PublicMcpSession::start(inputs, Instant::now() + Duration::from_secs(10))
      .expect("synthetic Basic Memory stream completes its handshake");
    let access = BrokerAccess::public_only(verified.archive.clone(), verified.snapshot.clone())
      .expect("verified archive and snapshot construct PublicOnly access");
    let generation = Arc::clone(access.public_generation.as_ref().expect("public generation binding"));
    let (commit, epoch) = {
      let generation = generation.lock().await;
      (generation.archive.commit().to_owned(), generation.epoch)
    };
    {
      let generation = generation.lock().await;
      let mut slot = generation.session.lock().expect("public MCP slot");
      slot.client = Some(PublicSessionProcess::Ready(client));
    }

    let listed = dispatch_with_snapshot_context(
      json!({"jsonrpc":"2.0","id":1,"method":"tools/list","params":{}}),
      access.clone(),
      verified.snapshot.clone(),
      None,
      None,
      None,
    )
    .await
    .expect("tools/list response");
    let tool_names = listed
      .pointer("/result/tools")
      .and_then(Value::as_array)
      .expect("public tools")
      .iter()
      .filter_map(|tool| tool.get("name").and_then(Value::as_str))
      .collect::<Vec<_>>();
    assert_eq!(tool_names, ["bm_read", "bm_search"]);

    let search = dispatch_with_snapshot_context(
      json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"bm_search","arguments":{"query":"workflow"}}}),
      access.clone(),
      verified.snapshot.clone(),
      None,
      None,
      None,
    )
    .await
    .expect("search response");
    let search_wire = serde_json::to_string(&search).expect("encode sanitized search");
    assert!(search_wire.contains("public/skills/check-email.md"));
    assert!(search_wire.contains("Read the verified public workflow."));
    assert!(!search_wire.contains("PRIVATE_CANARY_FROM_SEARCH_SNIPPET"));

    let read = dispatch_with_snapshot_context(
      json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"bm_read","arguments":{"identifier":"public/skills/check-email.md"}}}),
      access.clone(),
      verified.snapshot.clone(),
      None,
      None,
      None,
    )
    .await
    .expect("read response");
    assert_eq!(
      read.pointer("/result/content/0/text").and_then(Value::as_str),
      Some(std::str::from_utf8(&fixture.public_source).expect("fixture source UTF-8")),
      "broker read response: {read}"
    );
    let resolved = verified
      .snapshot
      .explicit_snapshot
      .as_ref()
      .expect("verified explicit snapshot");
    assert!(
      sanitized_public_source_response(
        "public/skills/check-email.md",
        &json!({"content":[{"type":"text","text":"unrelated public note"}]}),
        resolved,
        &verified.archive,
      )
      .await
      .is_err(),
      "a successful but unrelated MCP read must not be relabeled as the requested source"
    );
    assert!(
      sanitized_public_source_response(
        "public/skills/check-email.md",
        &json!({"isError":true,"content":[{"type":"text","text":"Read the verified public workflow.\n"}]}),
        resolved,
        &verified.archive,
      )
      .await
      .is_err(),
      "an MCP error cannot be masked by local manifest bytes"
    );
    let recorded = fs::read_to_string(calls).expect("synthetic MCP call log");
    assert!(recorded.contains("\"identifier\": \"public/skills/check-email.md\""));
    assert!(recorded.contains("\"project\": \"sot-public\""));

    let session_slot = Arc::clone(&generation.lock().await.session);
    assert!(public_session_ready(&session_slot, &commit, epoch));
    {
      let mut slot = session_slot.lock().expect("public MCP slot");
      let Some(PublicSessionProcess::Ready(client)) = slot.client.as_mut() else {
        panic!("synthetic session handshake succeeded");
      };
      assert!(
        client
          .call_tool(
            "bm_read",
            &json!({"identifier":"public/missing.md"}),
            Instant::now() + Duration::from_secs(5)
          )
          .is_err()
      );
      assert!(client.is_usable(), "a tool refusal preserves the transport");
      assert!(
        client
          .call_tool("bm_search", &json!({"query":"cancel on deadline"}), Instant::now())
          .is_err()
      );
      drop(slot);
    }
    assert!(
      !public_session_ready(&session_slot, &commit, epoch),
      "transport failure demotes the session from the public tool list"
    );

    let client = {
      let generation = generation.lock().await;
      let mut slot = generation.session.lock().expect("public MCP slot");
      slot
        .validate(&commit, epoch)
        .expect("client remains bound to active generation");
      match slot.client.take().expect("installed synthetic session") {
        PublicSessionProcess::Ready(client) => client,
        PublicSessionProcess::Failed(_) => panic!("synthetic session handshake succeeded"),
      }
    };
    let mut client = client;
    let cleanup = client
      .stop_before(Instant::now() + Duration::from_secs(10))
      .expect("observe synthetic supervisor cleanup");
    assert_eq!(cleanup.reap_status, ReapStatus::Reaped);
    remove_dir_all(client_root).expect("remove synthetic client fixture");
  }

  #[test]
  fn public_and_owner_socket_names_are_distinct() {
    let state = temp_dir().join(format!("socket-scope-{}", id()));
    let owner = socket_path(&state).expect("owner socket path");
    let public = public_socket_path(&state).expect("public socket path");
    assert_ne!(owner, public);
    assert_ne!(state.join("mcp-client"), state.join("public-mcp-client"));
    fs::remove_dir(owner.parent().expect("owner socket directory")).expect("remove owner socket directory");
    fs::remove_dir(public.parent().expect("public socket directory")).expect("remove public socket directory");
  }

  #[tokio::test]
  async fn public_broker_shutdown_reaps_child_after_server_task_panics() {
    check_public_broker_shutdown_after_task_failure(true).await;
  }

  #[tokio::test]
  async fn public_broker_shutdown_reports_an_accept_error_after_reaping() {
    check_public_broker_shutdown_after_task_failure(false).await;
  }

  async fn check_public_broker_shutdown_after_task_failure(panic_task: bool) {
    let fixture = verified_public_fixture();
    generate_fixture_manifest(&fixture).await;
    let verified = construct_verified_public_generation(&fixture.inputs, &fixture.runtime)
      .await
      .expect("trusted inputs construct the verified archive");
    let access = BrokerAccess::public_only(verified.archive.clone(), verified.snapshot.clone())
      .expect("verified archive and snapshot construct PublicOnly access");
    let (inputs, client_root, _) = super::super::public_session_client::synthetic_test_fixture();
    let client = PublicMcpSession::start(inputs, Instant::now() + Duration::from_secs(10))
      .expect("synthetic public session starts");
    let generation = Arc::clone(access.public_generation.as_ref().expect("public generation binding"));
    generation
      .lock()
      .await
      .session
      .lock()
      .expect("public session slot")
      .client = Some(PublicSessionProcess::Ready(client));

    let broker_root = fixture.root.join("broker-shutdown");
    create_dir_all(&broker_root).expect("create test broker root");
    let lock_path = broker_root.join("lock");
    let state_lock = Arc::new(File::create(&lock_path).expect("create state lock"));
    let socket = broker_root.join("test.sock");
    fs::write(&socket, b"replacement path").expect("create replaced socket path");
    let (release_task, task_release) = tokio::sync::oneshot::channel();
    let task = tokio::spawn(async move {
      let _ = task_release.await;
      assert!(!panic_task, "synthetic accept loop failure");
      Err("public MCP broker accept failed: synthetic accept loop failure".to_owned())
    });
    let mut broker = PublicMcpBroker {
      task,
      task_complete: false,
      task_error: None,
      shutdown: None,
      access,
      socket: socket.clone(),
      client: broker_root.join("mcp-client"),
      _state_lock: state_lock,
      stopped: false,
    };
    assert!(
      tokio::time::timeout(Duration::from_millis(25), broker.wait_for_exit())
        .await
        .is_err()
    );
    release_task.send(()).expect("release accept task after cancelled wait");
    let observed = broker
      .wait_for_exit()
      .await
      .expect_err("accept task failure must be observable");
    assert!(observed.contains("synthetic accept loop failure"));
    let session_slot = Arc::clone(&generation.lock().await.session);
    let (guard_acquired_sender, guard_acquired_receiver) = std::sync::mpsc::channel();
    let (release_guard_sender, release_guard_receiver) = std::sync::mpsc::channel();
    let blocker = std::thread::spawn(move || {
      let _guard = session_slot.lock().expect("hold public slot for cleanup timeout");
      guard_acquired_sender.send(()).expect("notify that slot is held");
      release_guard_receiver.recv().expect("wait for test to release slot");
    });
    guard_acquired_receiver
      .recv()
      .expect("the blocker holds the session slot");
    let busy_error = broker
      .shutdown(Instant::now() + Duration::from_millis(25))
      .await
      .expect_err("a busy process slot keeps shutdown retryable");
    assert!(busy_error.contains("in-flight public request"));
    assert!(broker.task_complete, "server task completion is cached before cleanup");
    assert!(!broker.stopped);
    release_guard_sender.send(()).expect("release session slot");
    blocker.join().expect("slot blocker joins");
    let socket_error = broker
      .shutdown(Instant::now() + Duration::from_secs(10))
      .await
      .expect_err("a replaced socket path keeps shutdown retryable");
    assert!(socket_error.contains("replaced by a non-socket"));
    assert!(!broker.stopped, "socket unlink failure leaves shutdown retryable");
    fs::remove_file(socket).expect("remove replaced socket path");
    let error = broker
      .shutdown(Instant::now() + Duration::from_secs(10))
      .await
      .expect_err("server task failure is reported after child cleanup");
    assert!(error.contains("synthetic accept loop failure"));
    assert!(broker.stopped, "cleanup completes after server failure");
    assert!(broker.shutdown(Instant::now() + Duration::from_secs(1)).await.is_ok());
    assert!(
      generation
        .lock()
        .await
        .session
        .lock()
        .expect("public session slot")
        .client
        .is_none()
    );
    remove_dir_all(client_root).expect("remove synthetic client fixture");
    remove_dir_all(broker_root).expect("remove test broker root");
  }

  #[tokio::test]
  async fn abandoned_public_startup_reaps_after_handshake() {
    let (inputs, client_root, _) = super::super::public_session_client::synthetic_test_fixture();
    let client = PublicMcpSession::start(inputs, Instant::now() + Duration::from_secs(10))
      .expect("synthetic public session starts");
    let slot = Arc::new(Mutex::new(PublicSessionSlot::empty("a".repeat(40).as_str(), 0)));
    {
      let mut active = slot.lock().expect("public session slot");
      active.cleanup_pending = true;
      active.client = Some(PublicSessionProcess::Ready(client));
    }
    let (result_sender, result_receiver) = tokio::sync::oneshot::channel::<StdResult<(), String>>();
    drop(result_receiver);
    let (ownership_sender, ownership_receiver) = std::sync::mpsc::channel();
    drop(ownership_sender);
    deliver_public_start_result(result_sender, Ok(()), &ownership_receiver, Arc::clone(&slot));
    let deadline = Instant::now() + Duration::from_secs(10);
    while slot.lock().expect("public session slot").client.is_some() && Instant::now() < deadline {
      tokio::time::sleep(Duration::from_millis(20)).await;
    }
    let active = slot.lock().expect("public session slot");
    assert!(active.client.is_none(), "abandoned startup cannot orphan the MCP child");
    assert!(!active.cleanup_pending, "confirmed reap releases the dedicated slot");
    drop(active);
    remove_dir_all(client_root).expect("remove synthetic client fixture");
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
      json!({"jsonrpc":"2.0","id":21,"method":"tools/call","params":{"name":"bm_read","arguments":{"identifier":"private/secret.md","exact_source":true}}}),
    ] {
      let response = tokio::time::timeout(
        Duration::from_millis(100),
        dispatch_with_snapshot_context(request, access.clone(), verified.snapshot.clone(), None, None, None),
      )
      .await
      .expect("out-of-scope exact reads fail before waiting for the generation lock")
      .expect("request-specific denial response");
      assert!(response.pointer("/error/message").is_some());
    }
    drop(binding_guard);
    {
      let generation = binding.lock().await;
      generation.session.lock().expect("public session slot").epoch = 1;
    }
    let stale_slot = dispatch_with_snapshot_context(
      json!({"jsonrpc":"2.0","id":27,"method":"ping","params":{}}),
      access.clone(),
      verified.snapshot.clone(),
      None,
      None,
      None,
    )
    .await
    .expect("stale public client slot returns an error response");
    assert!(
      stale_slot
        .pointer("/error/message")
        .and_then(Value::as_str)
        .is_some_and(|message| message.contains("stale generation"))
    );
    {
      let generation = binding.lock().await;
      let mut slot = generation.session.lock().expect("public session slot");
      slot.epoch = 0;
      slot.cleanup_pending = true;
    }
    let pending_cleanup = dispatch_with_snapshot_context(
      json!({"jsonrpc":"2.0","id":28,"method":"ping","params":{}}),
      access.clone(),
      verified.snapshot.clone(),
      None,
      None,
      None,
    )
    .await
    .expect("pending cleanup returns an error response");
    assert!(
      pending_cleanup
        .pointer("/error/message")
        .and_then(Value::as_str)
        .is_some_and(|message| message.contains("cleanup is still pending"))
    );
    binding
      .lock()
      .await
      .session
      .lock()
      .expect("public session slot")
      .cleanup_pending = false;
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
    assert!(initialized.pointer("/result/capabilities/resources").is_some());
    assert!(
      initialized
        .pointer("/result/capabilities/extensions/io.modelcontextprotocol~1skills")
        .is_some()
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
    .expect("public exact-read rejection");
    assert!(
      exact
        .pointer("/error/message")
        .and_then(Value::as_str)
        .is_some_and(|message| message.contains("catalog is unavailable"))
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
      json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"skills_select","arguments":{}}}),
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
        .is_some_and(|message| message.contains("catalog is unavailable"))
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
        .is_some_and(|message| message.contains("catalogs are unavailable")),
      "legacy detail requires installed catalogs: {skill_detail}"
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
        .is_some_and(|message| message.contains("catalogs are unavailable"))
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
    assert!(
      in_flight_response
        .pointer("/error/message")
        .and_then(Value::as_str)
        .is_some_and(|message| message.contains("generation changed during request")),
      "an in-flight response from a generation that was replaced must fail closed"
    );
    let refreshed = tokio::time::timeout(Duration::from_secs(10), refresh)
      .await
      .expect("refresh completed after the in-flight request")
      .expect("refresh task completed")
      .expect("refresh rebinds only the existing public generation");
    let (live_access, live_snapshot) = access
      .pin_public_context()
      .await
      .expect("pin refreshed endpoint context");
    assert_eq!(live_access.expected_epoch, refreshed.expected_epoch);
    assert_eq!(
      live_snapshot
        .explicit_snapshot
        .as_ref()
        .expect("public snapshot")
        .commit,
      next_inputs.commit
    );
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
      live_access,
      live_snapshot,
      selector.clone(),
      skills_selector.clone(),
      project_map.clone(),
    )
    .await
    .expect("new generation public exact read denial");
    assert!(
      new_exact
        .pointer("/error/message")
        .and_then(Value::as_str)
        .is_some_and(|message| message.contains("catalog is unavailable"))
    );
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
    let marker = fixture.root.join("slow-verifier.marker");
    let role_directory = fixture.root.join("hang-role");
    fs::create_dir_all(&role_directory).expect("create hanging verifier role directory");
    let hang_role = role_directory.join("verifier-hang");
    let source = super::super::process_entry::locate_sibling_bin("supervisor-fixtures").expect("locate fixtures bin");
    for role_name in ["verifier-hang", "verifier-late-marker"] {
      let target = role_directory.join(role_name);
      fs::hard_link(&source, &target)
        .or_else(|_| fs::copy(&source, &target).map(|_| ()))
        .unwrap_or_else(|_| panic!("install {role_name} role"));
    }
    let _guard = super::super::public_generation::verifier_hooks::override_guard(
      hang_role,
      vec![marker.to_string_lossy().into_owned()],
    );
    fixture.runtime.timeout = Duration::from_millis(200);
    let started = Instant::now();
    let Err(error) = run_verifier_process(&fixture.inputs, &fixture.runtime, "--verify-manifest").await else {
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
      json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"rules_select","arguments":{"project":configuration::APP_SLUG}}}),
      json!({"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"bm_search","arguments":{"query":"private","scope":"owner"},"scope":"owner"}}),
      json!({"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"bm_read","arguments":{"identifier":"private/hidden.md"}}}),
      json!({"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"bm_read","arguments":{"identifier":"public/skills/check-email.md","exact_source":true,"expected_snapshot_commit":fixture.inputs.commit}}}),
      json!({"jsonrpc":"2.0","id":11,"method":"tools/call","params":{"name":"skills_select","arguments":{}}}),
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
    assert_eq!(public_tools, ["bm_read", "skills_select"]);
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
        json!({"jsonrpc":"2.0","id":13,"method":"tools/call","params":{"name":"skills_select","arguments":{}}}),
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
      &[json!({"jsonrpc":"2.0","id":16,"method":"tools/call","params":{"name":"skills_select","arguments":{}}})],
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
  fn public_session_slot_rejects_stale_epochs_and_retains_unconfirmed_cleanup() {
    let mut slot = PublicSessionSlot::empty("a".repeat(40).as_str(), 7);
    assert!(slot.validate("a".repeat(40).as_str(), 7).is_ok());
    assert!(slot.validate("a".repeat(40).as_str(), 8).is_err());
    assert!(slot.validate("b".repeat(40).as_str(), 7).is_err());

    slot.cleanup_pending = true;
    let unconfirmed = SupervisorCleanupOutcome {
      reap_status: ReapStatus::Unconfirmed,
      diagnostics: Some("synthetic unreaped child".into()),
    };
    assert!(finalize_public_session_cleanup(&mut slot, &unconfirmed).is_err());
    assert!(slot.cleanup_pending, "unconfirmed cleanup keeps the slot unavailable");

    let reaped = SupervisorCleanupOutcome {
      reap_status: ReapStatus::Reaped,
      diagnostics: None,
    };
    assert!(finalize_public_session_cleanup(&mut slot, &reaped).is_ok());
    assert!(!slot.cleanup_pending);
  }

  #[tokio::test]
  async fn public_replacement_preserves_the_generation_when_reaping_is_unconfirmed() {
    let fixture = verified_public_fixture();
    generate_fixture_manifest(&fixture).await;
    let current = construct_verified_public_generation(&fixture.inputs, &fixture.runtime)
      .await
      .expect("current public generation");
    let access =
      BrokerAccess::public_only(current.archive.clone(), current.snapshot.clone()).expect("public scope binding");
    let (next_inputs, _) = refreshed_public_inputs(&fixture);
    generate_manifest_for(&next_inputs, &fixture.runtime).await;
    let next = construct_verified_public_generation(&next_inputs, &fixture.runtime)
      .await
      .expect("replacement public generation");
    let deadline = Instant::now() + Duration::from_secs(10);
    assert!(
      access
        .suspend_public_session(&next.archive, &next.snapshot, true, deadline)
        .await
        .is_err()
    );
    let generation = access.public_generation.as_ref().expect("public scope binding");
    let slot = {
      let mut active = generation.lock().await;
      assert!(active.accepting, "reconnect rejects another commit before suspending");
      active.accepting = false;
      Arc::clone(&active.session)
    };
    {
      let mut slot = slot.lock().expect("public session slot");
      slot.cleanup_pending = true;
      let outcome = SupervisorCleanupOutcome {
        reap_status: ReapStatus::Unconfirmed,
        diagnostics: Some("synthetic unreaped child".into()),
      };
      assert!(finalize_public_session_cleanup(&mut slot, &outcome).is_err());
      drop(slot);
    }
    let rejected = access
      .replace_public_binding(next.archive, next.snapshot, deadline)
      .await;
    assert!(matches!(rejected, Err(message) if message.contains("confirmed teardown")));
    let active = generation.lock().await;
    assert_eq!(active.epoch, access.expected_epoch);
    assert_eq!(active.archive.commit(), current.archive.commit());
    assert!(!active.accepting, "no requests resume after unconfirmed teardown");
    drop(active);
    assert!(slot.lock().expect("public session slot").cleanup_pending);
  }

  #[tokio::test]
  async fn public_replacement_waits_only_until_the_in_flight_request_deadline() {
    let slot = Arc::new(Mutex::new(PublicSessionSlot::empty("pinned", 0)));
    let request_slot = Arc::clone(&slot);
    let (locked, request_started) = tokio::sync::oneshot::channel();
    let (release, request_done) = std::sync::mpsc::channel();
    let request = std::thread::spawn(move || {
      let _guard = request_slot.lock().expect("hold the in-flight request slot");
      locked.send(()).expect("announce in-flight request");
      request_done.recv().expect("release in-flight request");
    });
    request_started.await.expect("in-flight request holds the slot");
    let deadline = Instant::now() + Duration::from_millis(25);
    let error = wait_and_retire_public_session(Arc::clone(&slot), deadline)
      .await
      .expect_err("an in-flight request holds the slot beyond the replacement deadline");
    assert!(error.contains("in-flight public request"));
    release.send(()).expect("release the in-flight request slot");
    request.join().expect("in-flight request completed");
    wait_and_retire_public_session(slot, Instant::now() + Duration::from_secs(1))
      .await
      .expect("replacement can retry after the in-flight request releases the slot");
  }

  #[tokio::test]
  async fn delayed_public_cleanup_cannot_retire_the_reconnected_session() {
    let fixture = verified_public_fixture();
    generate_fixture_manifest(&fixture).await;
    let current = construct_verified_public_generation(&fixture.inputs, &fixture.runtime)
      .await
      .expect("current public generation");
    let access =
      BrokerAccess::public_only(current.archive.clone(), current.snapshot.clone()).expect("public scope binding");
    let generation = access.public_generation.as_ref().expect("public generation binding");
    let old_slot = Arc::clone(&generation.lock().await.session);
    let cleanup_slot = Arc::clone(&old_slot);
    let (resume_cleanup, wait_to_clean) = std::sync::mpsc::channel();
    let delayed_cleanup = std::thread::spawn(move || {
      wait_to_clean.recv().expect("start the delayed cleanup after reconnect");
      cleanup_abandoned_public_start(cleanup_slot);
    });

    let deadline = Instant::now() + Duration::from_secs(10);
    access
      .suspend_public_session(&current.archive, &current.snapshot, true, deadline)
      .await
      .expect("retire the old session slot");
    let expired = access
      .replace_public_binding(current.archive.clone(), current.snapshot.clone(), Instant::now())
      .await;
    assert!(matches!(expired, Err(message) if message.contains("deadline elapsed during retired public session slot")));
    {
      let active = generation.lock().await;
      assert_eq!(active.epoch, access.expected_epoch);
      assert!(Arc::ptr_eq(&old_slot, &active.session));
      drop(active);
    }
    let held_slot = Arc::clone(&old_slot);
    let (locked, wait_for_slot) = tokio::sync::oneshot::channel();
    let (release_slot, wait_for_release) = std::sync::mpsc::channel();
    let holder = std::thread::spawn(move || {
      let _guard = held_slot.lock().expect("hold the old slot in a delayed request");
      locked.send(()).expect("announce the locked old slot");
      wait_for_release.recv().expect("wait to release the old slot");
    });
    wait_for_slot.await.expect("a delayed request holds the old slot");
    let reconnect_access = access.clone();
    let reconnect = tokio::spawn(async move {
      reconnect_access
        .replace_public_binding(current.archive, current.snapshot, deadline)
        .await
    });
    tokio::time::timeout(Duration::from_secs(1), async {
      while generation.try_lock().is_ok() {
        tokio::task::yield_now().await;
      }
    })
    .await
    .expect("replacement waits for the old slot with the generation pinned");
    release_slot.send(()).expect("release the old slot");
    holder.join().expect("the delayed request released the old slot");
    let rebound = reconnect
      .await
      .expect("replacement task completed")
      .expect("bind the same commit in a new session epoch");
    let (inputs, client_root, _) = super::super::public_session_client::synthetic_test_fixture();
    let session = PublicMcpSession::start(inputs, deadline).expect("start the reconnected synthetic session");
    let new_slot = Arc::clone(&generation.lock().await.session);
    new_slot.lock().expect("reconnected session slot").client = Some(PublicSessionProcess::Ready(session));
    resume_cleanup.send(()).expect("release the delayed cleanup");
    delayed_cleanup.join().expect("delayed cleanup completed");

    assert!(!Arc::ptr_eq(&new_slot, &old_slot));
    assert!(public_session_ready(
      &new_slot,
      &fixture.inputs.commit,
      rebound.expected_epoch
    ));
    wait_and_retire_public_session(new_slot, Instant::now() + Duration::from_secs(10))
      .await
      .expect("retire the successor explicitly");
    remove_dir_all(client_root).expect("remove synthetic client fixture");
  }

  #[test]
  fn public_exact_source_response_rejects_unbound_payloads_and_metadata() {
    let body = "verified public source";
    let commit = "a".repeat(40);
    let response = json!({
      "content":[{"type":"text","text":body}],
      "structuredContent":{"source_sha256":sha256_hex(body.as_bytes()),"snapshot_commit":commit}
    });
    assert_eq!(public_exact_source_body(&response, &commit), Ok(body));

    let mut extra_content = response.clone();
    extra_content["content"]
      .as_array_mut()
      .expect("content array")
      .push(json!({
        "type":"text",
        "text":"unverified private companion"
      }));
    assert!(public_exact_source_body(&extra_content, &commit).is_err());

    let mut wrong_digest = response.clone();
    wrong_digest["structuredContent"]["source_sha256"] = json!("0".repeat(64));
    assert!(public_exact_source_body(&wrong_digest, &commit).is_err());

    let mut wrong_generation = response.clone();
    wrong_generation["structuredContent"]["snapshot_commit"] = json!("b".repeat(40));
    assert!(public_exact_source_body(&wrong_generation, &commit).is_err());

    let mut extra_metadata = response;
    extra_metadata["isError"] = json!(true);
    assert!(public_exact_source_body(&extra_metadata, &commit).is_err());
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
    let generation = state_dir.join(format!("{}fixture", configuration::MEMORY_PREFIX));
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
    let launcher_source = r#"#!/bin/sh
while IFS= read -r line || [ -n "$line" ]; do
  id=$(printf '%s' "$line" | grep -m 1 -o '"id":[0-9]*' | cut -d: -f2)
  [ -n "$id" ] || continue
  method=$(printf '%s' "$line" | grep -m 1 -o '"method":"[^"]*"' | cut -d'"' -f4)
  case "$method" in
    initialize) result='{"protocolVersion":"2024-11-05"}' ;;
    tools/list) result='{"tools":[{"name":"bm_search"},{"name":"bm_read"}]}' ;;
    tools/call)
      rest=${line#*\"arguments\":}
      case "$rest" in
        *,\"name\":*) arguments=${rest%%,\"name\":*} ;;
        *) arguments=${rest%\}\}} ;;
      esac
      escaped=$(printf '%s' "$arguments" | sed 's/\\/\\\\/g; s/"/\\"/g')
      result=$(printf '{"content":[{"type":"text","text":"%s"}]}' "$escaped")
      ;;
    *) result='{}' ;;
  esac
  printf '{"jsonrpc":"2.0","id":%s,"result":%s}\n' "$id" "$result"
done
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
    let commit_marker = state_dir.join(format!("{}generation-a/snapshot.commit", configuration::MEMORY_PREFIX));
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
    let directory = state_dir.join(format!("{}{generation}", configuration::MEMORY_PREFIX));
    fs::create_dir_all(directory.join("source/library")).expect("create synthetic generation");
    fs::write(
      directory.join("snapshot.commit"),
      format!("{}\n", commit_char.to_string().repeat(40)),
    )
    .expect("write synthetic snapshot marker");
    let marker = serde_json::to_string(marker).expect("encode synthetic marker");
    let (switch_pointer, switch_launcher, switch_marker, change_commit) = switch_on_first_tool_call.map_or_else(
      || (String::new(), String::new(), String::new(), String::new()),
      |(pointer, next_launcher, marker, commit_path)| {
        (
          pointer.to_string_lossy().into_owned(),
          next_launcher.to_string_lossy().into_owned(),
          marker.to_string_lossy().into_owned(),
          commit_path.map_or_else(String::new, |path| path.to_string_lossy().into_owned()),
        )
      },
    );
    let quoted = |value: &str| format!("'{}'", value.replace('\'', "'\\''"));
    let launcher = directory.join("serve-mcp.sh");
    let source = r#"#!/bin/sh
marker_json=__MARKER_JSON__
switch_pointer=__SWITCH_POINTER__
switch_launcher=__SWITCH_LAUNCHER__
switch_marker=__SWITCH_MARKER__
change_commit=__CHANGE_COMMIT__
while IFS= read -r line || [ -n "$line" ]; do
  id=$(printf '%s' "$line" | grep -m 1 -o '"id":[0-9]*' | cut -d: -f2)
  [ -n "$id" ] || continue
  method=$(printf '%s' "$line" | grep -m 1 -o '"method":"[^"]*"' | cut -d'"' -f4)
  case "$method" in
    initialize) result='{"protocolVersion":"2024-11-05"}' ;;
    tools/list) result='{"tools":[{"name":"bm_search"},{"name":"bm_read"}]}' ;;
    tools/call)
      if [ -n "$switch_pointer" ] && [ ! -e "$switch_marker" ]; then
        printf '%s' "$switch_launcher" > "$switch_pointer.regression-tmp"
        mv "$switch_pointer.regression-tmp" "$switch_pointer"
        : > "$switch_marker"
        if [ -n "$change_commit" ]; then
          printf 'ffffffffffffffffffffffffffffffffffffffff\n' > "$change_commit"
        fi
        exit 0
      fi
      result="{\"content\":[{\"type\":\"text\",\"text\":$marker_json}]}"
      ;;
    *) result='{}' ;;
  esac
  printf '{"jsonrpc":"2.0","id":%s,"result":%s}\n' "$id" "$result"
done
"#
    .replace("__MARKER_JSON__", &quoted(&marker))
    .replace("__SWITCH_POINTER__", &quoted(&switch_pointer))
    .replace("__SWITCH_LAUNCHER__", &quoted(&switch_launcher))
    .replace("__SWITCH_MARKER__", &quoted(&switch_marker))
    .replace("__CHANGE_COMMIT__", &quoted(&change_commit));
    fs::write(&launcher, source).expect("write synthetic MCP launcher");
    set_permissions(&launcher, Permissions::from_mode(0o700)).expect("make synthetic launcher executable");
    launcher
  }

  #[tokio::test]
  #[allow(clippy::too_many_lines)]
  async fn nested_rust_rules_are_scoped_and_read_from_the_selected_snapshot() {
    let (state_dir, launcher, _) = temp_snapshot();
    let source_root = launcher.parent().expect("snapshot generation").join("source/library");
    let entries = [
      (
        "public/rules/rust/core.md",
        "---\nid: rule-rust-core\ntype: rule\nlifecycle: active\nvisibility: public\nscope: {languages: [rust]}\nsummary: Rust core\nalways: true\n---\n\nCore body.\n",
      ),
      (
        "internal/rules/source-of-truth/prelude-macros.md",
        String::leak(format!(
          "---\nid: rule-rust-prelude-macros\ntype: rule\nlifecycle: active\nvisibility: public\nscope: {{projects: [{}], languages: [rust]}}\nsummary: Macro exports\n---\n\nMacro body.\n",
          configuration::APP_SLUG
        )) as &str,
      ),
    ];
    for (relative, source) in entries {
      let path = source_root.join(relative);
      fs::create_dir_all(path.parent().expect("rule parent")).expect("create rule directory");
      fs::write(path, source).expect("write synthetic rule");
    }
    let pointer = state_dir.join("current-launcher");
    fs::write(&pointer, launcher.as_os_str().as_encoded_bytes()).expect("write active launcher pointer");
    let session = Arc::new(Mutex::new(SessionSlot::empty()));
    let selected = dispatch_tool_call(
      json!(1),
      "rules_select",
      json!({"project":configuration::APP_SLUG,"language":"rust","path":"macros/declarative/src/lib.rs"}),
      Arc::clone(&session),
      pointer.clone(),
    )
    .await;
    let rules = selected["result"]["structuredContent"]["rules"]
      .as_array()
      .expect("selected rules");
    assert_eq!(rules.len(), 2);
    assert!(rules.iter().any(|rule| rule["id"] == "rule-rust-core"));
    assert!(rules.iter().any(|rule| rule["id"] == "rule-rust-prelude-macros"));
    let commit = selected["result"]["structuredContent"]["snapshot_commit"].clone();
    let application = dispatch_tool_call(
      json!(5),
      "rules_select",
      json!({"project":configuration::APP_SLUG,"language":"rust","path":"interfaces/cli/src/main.rs"}),
      Arc::clone(&session),
      pointer.clone(),
    )
    .await;
    let rules = application["result"]["structuredContent"]["rules"]
      .as_array()
      .expect("application rules");
    assert!(rules.iter().any(|rule| rule["id"] == "rule-rust-prelude-macros"));
    let exact = dispatch_tool_call(
      json!(2),
      "bm_read",
      json!({"identifier":entries[1].0,"exact_source":true,"expected_snapshot_commit":commit}),
      Arc::clone(&session),
      pointer.clone(),
    )
    .await;
    assert_eq!(
      exact.pointer("/result/content/0/text").and_then(Value::as_str),
      Some(entries[1].1)
    );
    let other = dispatch_tool_call(
      json!(3),
      "rules_select",
      json!({"project":"other-project","language":"rust","path":"macros/declarative/src/lib.rs"}),
      Arc::clone(&session),
      pointer.clone(),
    )
    .await;
    let rules = other["result"]["structuredContent"]["rules"]
      .as_array()
      .expect("other project rules");
    assert_eq!(rules.len(), 1);
    assert_eq!(rules[0]["id"], "rule-rust-core");

    let socket = state_dir.join("rule-test.sock");
    let listener = UnixListener::bind(&socket).expect("bind synthetic broker socket");
    let (selector, skills_selector, project_map) = selector_resources();
    let server_session = Arc::clone(&session);
    let server_pointer = pointer.clone();
    let server = tokio::spawn(async move {
      for _ in 0..5 {
        let (stream, _) = listener.accept().await.expect("accept synthetic broker connection");
        handle(
          stream,
          BrokerAccess::owner_vault(Arc::clone(&server_session)),
          server_pointer.clone(),
          selector.clone(),
          skills_selector.clone(),
          project_map.clone(),
          None,
          None,
        )
        .await
        .expect("broker handles request");
      }
    });
    let stream = UnixStream::connect(&socket).await.expect("connect to synthetic broker");
    let (reader, mut writer) = split(stream);
    let mut reader = TokioBufReader::new(reader);
    let mut line = String::new();
    let request = json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{
      "name":"rules_select","arguments":{"project":configuration::APP_SLUG,"language":"rust","path":"macros/declarative/src/lib.rs"}
    }});
    let mut encoded = serde_json::to_vec(&request).expect("encode selection request");
    encoded.push(b'\n');
    writer.write_all(&encoded).await.expect("send selection request");
    reader.read_line(&mut line).await.expect("read selection response");
    let response: Value = serde_json::from_str(&line).expect("decode selection response");
    assert_eq!(
      response["result"]["structuredContent"]["rules"]
        .as_array()
        .expect("socket rules")
        .len(),
      2
    );
    let socket_commit = response["result"]["structuredContent"]["snapshot_commit"].clone();
    let stream = UnixStream::connect(&socket)
      .await
      .expect("reconnect to synthetic broker");
    let (reader, mut writer) = split(stream);
    let mut reader = TokioBufReader::new(reader);
    let request = json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{
      "name":"bm_read","arguments":{"identifier":entries[1].0,"exact_source":true,"expected_snapshot_commit":socket_commit}
    }});
    let mut encoded = serde_json::to_vec(&request).expect("encode exact read request");
    encoded.push(b'\n');
    writer.write_all(&encoded).await.expect("send exact read request");
    line.clear();
    reader.read_line(&mut line).await.expect("read exact source response");
    let response: Value = serde_json::from_str(&line).expect("decode exact source response");
    assert_eq!(
      response.pointer("/result/content/0/text").and_then(Value::as_str),
      Some(entries[1].1)
    );
    for (id, arguments, expected_rule_count, expected_special_rule) in [
      (
        7,
        json!({"project":configuration::APP_SLUG,"language":"rust","path":"interfaces/cli/src/main.rs"}),
        2,
        true,
      ),
      (
        8,
        json!({"project":"other-project","language":"rust","path":"macros/declarative/src/lib.rs"}),
        1,
        false,
      ),
    ] {
      let stream = UnixStream::connect(&socket)
        .await
        .expect("reconnect to synthetic broker");
      let (reader, mut writer) = split(stream);
      let mut reader = TokioBufReader::new(reader);
      let request = json!({"jsonrpc":"2.0","id":id,"method":"tools/call","params":{
        "name":"rules_select","arguments":arguments
      }});
      let mut encoded = serde_json::to_vec(&request).expect("encode scoped selection request");
      encoded.push(b'\n');
      writer.write_all(&encoded).await.expect("send scoped selection request");
      line.clear();
      reader
        .read_line(&mut line)
        .await
        .expect("read scoped selection response");
      let response: Value = serde_json::from_str(&line).expect("decode scoped selection response");
      let rules = response["result"]["structuredContent"]["rules"]
        .as_array()
        .expect("scoped socket rules");
      assert_eq!(rules.len(), expected_rule_count);
      assert_eq!(
        rules.iter().any(|rule| rule["id"] == "rule-rust-prelude-macros"),
        expected_special_rule
      );
    }
    fs::write(
      launcher.parent().expect("generation").join("snapshot.commit"),
      format!("{}\n", "b".repeat(40)),
    )
    .expect("change snapshot commit for socket exact-read check");
    let stream = UnixStream::connect(&socket)
      .await
      .expect("reconnect for stale exact read");
    let (reader, mut writer) = split(stream);
    let mut reader = TokioBufReader::new(reader);
    let request = json!({"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"bm_read","arguments":{
      "identifier":entries[1].0,"exact_source":true,"expected_snapshot_commit":socket_commit
    }}});
    let mut encoded = serde_json::to_vec(&request).expect("encode stale exact read request");
    encoded.push(b'\n');
    writer.write_all(&encoded).await.expect("send stale exact read request");
    line.clear();
    reader
      .read_line(&mut line)
      .await
      .expect("read stale exact read response");
    let response: Value = serde_json::from_str(&line).expect("decode stale exact read response");
    assert!(response.get("error").is_some());
    writer.shutdown().await.expect("close synthetic broker request stream");
    server.await.expect("broker task joins");

    fs::write(
      launcher.parent().expect("generation").join("snapshot.commit"),
      format!("{}\n", "b".repeat(40)),
    )
    .expect("change snapshot commit");
    let stale = dispatch_tool_call(
      json!(4),
      "bm_read",
      json!({"identifier":entries[1].0,"exact_source":true,"expected_snapshot_commit":commit}),
      session,
      pointer,
    )
    .await;
    assert!(stale.get("error").is_some());
    fs::remove_dir_all(state_dir).expect("remove isolated snapshot fixture");
  }

  #[tokio::test]
  #[allow(clippy::too_many_lines)]
  async fn rule_selection_returns_summary_then_snapshot_pinned_source() {
    let (state_dir, launcher, source_path) = temp_snapshot();
    let source = format!("---\nid: rule-example\ntype: rule\nlifecycle: active\nscope: {{languages: [rust], projects: [{}]}}\nsummary: Summary only é\n---\n\nFull rule body.\n", configuration::APP_SLUG).into_bytes();
    fs::write(&source_path, &source).expect("write archived rule");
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
        "params":{"name":"rules_select","arguments":{"project":configuration::APP_SLUG,"language":"rust"}}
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
      Some(std::str::from_utf8(&source).expect("source is UTF-8"))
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
  #[allow(clippy::too_many_lines)]
  async fn owner_skill_selection_requires_active_visibility_and_snapshot_pin() {
    let (state_dir, launcher, _) = temp_snapshot();
    let snapshot =
      ResolvedSnapshot::from_generation(&state_dir, &launcher, "The explicit snapshot has no source tree.")
        .expect("resolve synthetic snapshot");
    let context = SnapshotContext {
      launcher_pointer: None,
      explicit_snapshot: Some(snapshot.clone()),
    };
    let private_path = snapshot.source_root.join("private/skills/account.md");
    fs::create_dir_all(private_path.parent().expect("private skills parent")).expect("create private skill fixture");
    let private_source = "---\nid: skill-account\ntype: skill\ntitle: Account Skill\ncreated: 2026-12-10\nmodified: 2026-12-10\nauthor: manual\nsource_tool: manual\nvisibility: private\nlifecycle: active\nstatus: active\ndescription: Synthetic private skill.\ntools: []\nagents: []\nsecrets: []\nversion: 1\ntags: []\n---\n\nSynthetic private body.\n";
    fs::write(&private_path, private_source).expect("write private skill");
    let session = Mutex::new(SessionSlot::empty());
    let private_arguments = json!({"visibility":"private"});
    let selection = parse_owner_skill_selection(Some(&private_arguments)).expect("parse private visibility");
    let selected = call_owner_skills_select(&session, &context, None, &selection).expect("select private skill");
    assert_eq!(
      selected
        .pointer("/structuredContent/skills/0/path")
        .and_then(Value::as_str),
      Some("private/skills/account.md")
    );
    assert_eq!(
      selected
        .pointer("/structuredContent/snapshot_commit")
        .and_then(Value::as_str),
      Some(snapshot.commit.as_str())
    );

    let exact = call_exact_owner_skill_source(
      &session,
      &context,
      &json!({
        "identifier":"private/skills/account.md",
        "exact_source":true,
        "expected_snapshot_commit":snapshot.commit
      }),
      None,
    )
    .expect("read selected source");
    assert_eq!(
      exact.pointer("/content/0/text").and_then(Value::as_str),
      Some(private_source)
    );

    let internal_path = snapshot.source_root.join("internal/skills/staff.md");
    fs::create_dir_all(internal_path.parent().expect("internal skills parent")).expect("create internal skill fixture");
    let internal_source = private_source
      .replace("skill-account", "skill-staff")
      .replace("Account Skill", "Staff Skill")
      .replace("visibility: private", "visibility: internal");
    fs::write(&internal_path, &internal_source).expect("write internal skill");
    let internal_arguments = json!({"visibility":"internal"});
    let internal_selection = parse_owner_skill_selection(Some(&internal_arguments)).expect("parse internal visibility");
    let internal =
      call_owner_skills_select(&session, &context, None, &internal_selection).expect("select internal skill");
    assert_eq!(
      internal
        .pointer("/structuredContent/skills/0/path")
        .and_then(Value::as_str),
      Some("internal/skills/staff.md")
    );

    let public_policy_selection = dispatch_tool_request(
      json!({"name":"owner_skills_select","arguments":{"visibility":"private"}}),
      Arc::new(Mutex::new(SessionSlot::empty())),
      context.clone(),
      None,
      None,
      None,
      (BrokerPolicy::PublicOnly, None, None),
    )
    .await;
    assert!(
      public_policy_selection.is_err(),
      "public dispatch rejects owner selector calls"
    );
    let public_policy_read = dispatch_tool_request(
      json!({"name":"bm_read","arguments":{
        "identifier":"private/skills/account.md",
        "exact_source":true,
        "expected_snapshot_commit":snapshot.commit
      }}),
      Arc::new(Mutex::new(SessionSlot::empty())),
      context.clone(),
      None,
      None,
      None,
      (BrokerPolicy::PublicOnly, None, None),
    )
    .await;
    assert!(public_policy_read.is_err(), "public dispatch rejects owner exact reads");

    assert!(
      call_exact_owner_skill_source(
        &session,
        &context,
        &json!({
          "identifier":"private/skills/account.md",
          "exact_source":true,
          "expected_snapshot_commit":"ffffffffffffffffffffffffffffffffffffffff"
        }),
        None,
      )
      .is_err()
    );

    fs::write(
      &private_path,
      private_source.replace("visibility: private", "visibility: internal"),
    )
    .expect("misdeclare the private path visibility");
    assert!(call_owner_skills_select(&session, &context, None, &selection,).is_err());

    fs::write(&private_path, private_source).expect("restore private skill fixture");
    let (next_state_dir, next_launcher, _) = temp_snapshot();
    let next_snapshot_dir = next_launcher.parent().expect("next snapshot generation");
    let next_source_root = next_snapshot_dir.join("source/library");
    fs::create_dir_all(next_source_root.join("private/skills")).expect("create next snapshot private skills");
    fs::write(next_source_root.join("private/skills/account.md"), private_source)
      .expect("write next snapshot private skill");
    let next_commit = "b".repeat(40);
    fs::write(next_snapshot_dir.join("snapshot.commit"), format!("{next_commit}\n")).expect("pin next snapshot commit");
    let active_pointer = state_dir.join("active-launcher");
    fs::write(&active_pointer, launcher.as_os_str().as_encoded_bytes()).expect("point at selected snapshot");
    let active_context = SnapshotContext::active_pointer(active_pointer.clone());
    let active_session = Mutex::new(SessionSlot::empty());
    let active_selection = call_owner_skills_select(&active_session, &active_context, None, &selection)
      .expect("select from active snapshot");
    let first_commit = active_selection
      .pointer("/structuredContent/snapshot_commit")
      .and_then(Value::as_str)
      .expect("selection snapshot commit")
      .to_owned();
    fs::write(&active_pointer, next_launcher.as_os_str().as_encoded_bytes()).expect("switch active snapshot pointer");
    assert!(
      call_exact_owner_skill_source(
        &Mutex::new(SessionSlot::empty()),
        &active_context,
        &json!({
          "identifier":"private/skills/account.md",
          "exact_source":true,
          "expected_snapshot_commit":first_commit
        }),
        None,
      )
      .is_err()
    );

    fs::write(&private_path, private_source.replace("status: active", "status: draft"))
      .expect("make synthetic skill inactive");
    assert!(
      call_exact_owner_skill_source(
        &session,
        &context,
        &json!({
          "identifier":"private/skills/account.md",
          "exact_source":true,
          "expected_snapshot_commit":snapshot.commit
        }),
        None,
      )
      .is_err()
    );

    let public_selection = json!({
      "jsonrpc":"2.0","id":1,"method":"tools/call",
      "params":{"name":"owner_skills_select","arguments":{"visibility":"private"}}
    });
    assert!(
      BrokerAccess::authorize_public_request("tools/call", &public_selection, Some(&snapshot.commit), true,).is_err()
    );
    let public_exact_read = json!({
      "jsonrpc":"2.0","id":2,"method":"tools/call",
      "params":{"name":"bm_read","arguments":{
        "identifier":"private/skills/account.md",
        "exact_source":true,
        "expected_snapshot_commit":snapshot.commit
      }}
    });
    assert!(
      BrokerAccess::authorize_public_request("tools/call", &public_exact_read, Some(&snapshot.commit), true,).is_err()
    );
    assert!(parse_owner_skill_selection(Some(&json!({"visibility":"public"}))).is_err());

    fs::remove_dir_all(state_dir).expect("remove isolated snapshot fixture");
    fs::remove_dir_all(next_state_dir).expect("remove switched snapshot fixture");
  }

  #[tokio::test]
  #[allow(clippy::too_many_lines)]
  async fn owner_skill_bundle_route_is_visibility_and_snapshot_bound() {
    let (state_dir, launcher, _) = temp_snapshot();
    let next_generation = state_dir.join(format!("{}next", configuration::MEMORY_PREFIX));
    fs::create_dir_all(next_generation.join("source/library")).expect("create next synthetic source");
    let next_launcher = next_generation.join("serve-mcp.sh");
    fs::write(&next_launcher, "#!/bin/sh\n").expect("write next synthetic launcher");
    fs::write(next_generation.join("snapshot.commit"), format!("{}\n", "b".repeat(40)))
      .expect("assign a distinct next snapshot commit");
    let _cleanup = BrokerStateCleanup(state_dir.clone());
    let snapshot = ResolvedSnapshot::from_generation(&state_dir, &launcher, "missing synthetic source")
      .expect("resolve initial bundle snapshot");
    let source_root = snapshot.source_root.clone();
    let make_bundle = |visibility: &str, name: &str, status: &str| {
      let root = source_root.join(visibility).join("skills").join(name);
      fs::create_dir_all(root.join("references")).expect("create owner bundle fixture");
      fs::create_dir_all(root.join(".notes")).expect("create dot-prefixed owner bundle fixture");
      let metadata = json!({
        "id":format!("skill-{name}"),"type":"skill","title":format!("{name} bundle"),
        "created":"2026-12-10","modified":"2026-12-10","author":"manual","source_tool":"manual",
        "visibility":visibility,"lifecycle":"active","tags":[],"version":1,"status":status,
        "tools":[],"agents":[],"secrets":[]
      });
      let metadata_string = serde_json::to_string(&metadata).expect("encode owner bundle metadata");
      let yaml_string = serde_json::to_string(&metadata_string).expect("quote owner bundle metadata");
      fs::write(
        root.join("SKILL.md"),
        format!(
          "---\nname: {name}\ndescription: Synthetic owner bundle.\nmetadata:\n  sot: {yaml_string}\n---\n\nSynthetic {visibility} body.\n"
        ),
      )
      .expect("write owner bundle root");
      fs::write(
        root.join("references/guide.md"),
        format!("Synthetic {visibility} sidecar.\n"),
      )
      .expect("write owner bundle sidecar");
      fs::write(
        root.join(".notes/guide.md"),
        format!("Synthetic dot-prefixed {visibility} sidecar.\n"),
      )
      .expect("write dot-prefixed owner bundle sidecar");
      root
    };
    make_bundle("private", "private-bundle", "active");
    make_bundle("private", "private-draft", "draft");
    make_bundle("internal", "internal-bundle", "active");

    let pointer = state_dir.join("current-launcher");
    fs::write(&pointer, launcher.as_os_str().as_encoded_bytes()).expect("write active owner snapshot pointer");
    let context = SnapshotContext::active_pointer(pointer.clone());
    let (selector, skills_selector, _) = selector_resources();
    let session = Arc::new(Mutex::new(SessionSlot::empty()));
    let private_selection = dispatch_tool_request(
      json!({"name":"owner_skill_bundles_select","arguments":{"visibility":"private"}}),
      Arc::clone(&session),
      context.clone(),
      selector,
      skills_selector.clone(),
      None,
      (BrokerPolicy::OwnerVault, None, None),
    )
    .await
    .expect("owner selects private bundle manifests");
    let selected_skills = private_selection
      .pointer("/structuredContent/skills")
      .and_then(Value::as_array)
      .expect("private bundle manifest list");
    assert_eq!(selected_skills.len(), 1, "draft and internal bundles are not listed");
    assert_eq!(
      selected_skills[0].get("id").and_then(Value::as_str),
      Some("skill-private-bundle")
    );
    let resources = selected_skills[0]
      .get("resources")
      .and_then(Value::as_array)
      .expect("manifest contains its resource list");
    let resource_uri = resources
      .iter()
      .find_map(|resource| {
        resource
          .get("uri")
          .and_then(Value::as_str)
          .filter(|uri| uri.ends_with("/references/guide.md"))
      })
      .expect("manifest contains its sidecar URI")
      .to_owned();
    assert!(resource_uri.starts_with("owner-skill://"));
    assert!(!private_selection.to_string().contains("internal-bundle"));

    let sidecar = dispatch_skill_protocol_request(
      "resources/read",
      json!({"uri":resource_uri}),
      Arc::clone(&session),
      context.clone(),
      skills_selector.clone(),
      BrokerPolicy::OwnerVault,
    )
    .await
    .expect("owner reads selected private sidecar");
    assert_eq!(
      sidecar.pointer("/contents/0/text").and_then(Value::as_str),
      Some("Synthetic private sidecar.\n")
    );
    let hidden_uri = resources
      .iter()
      .find_map(|resource| {
        resource
          .get("uri")
          .and_then(Value::as_str)
          .filter(|uri| uri.contains("/.notes/"))
      })
      .expect("manifest contains dot-prefixed sidecar URI")
      .to_owned();
    let hidden_resource = dispatch_skill_protocol_request(
      "resources/read",
      json!({"uri":hidden_uri}),
      Arc::clone(&session),
      context.clone(),
      skills_selector.clone(),
      BrokerPolicy::OwnerVault,
    )
    .await
    .expect("owner reads the validated dot-prefixed resource");
    assert_eq!(
      hidden_resource.pointer("/contents/0/text").and_then(Value::as_str),
      Some("Synthetic dot-prefixed private sidecar.\n")
    );

    let mismatched_root = make_bundle("private", "mismatched-bundle", "active");
    let mismatched_skill = mismatched_root.join("SKILL.md");
    let mismatched_source = fs::read_to_string(&mismatched_skill).expect("read mismatch fixture");
    fs::write(
      &mismatched_skill,
      mismatched_source.replace(
        "\\\"visibility\\\":\\\"private\\\"",
        "\\\"visibility\\\":\\\"internal\\\"",
      ),
    )
    .expect("misdeclare owner bundle visibility");
    assert!(
      dispatch_tool_request(
        json!({"name":"owner_skill_bundles_select","arguments":{"visibility":"private"}}),
        Arc::new(Mutex::new(SessionSlot::empty())),
        context.clone(),
        None,
        skills_selector.clone(),
        None,
        (BrokerPolicy::OwnerVault, None, None),
      )
      .await
      .is_err(),
      "bundle metadata visibility must match its directory"
    );
    fs::remove_dir_all(mismatched_root).expect("remove visibility mismatch fixture");

    let owner_selector = json!({"name":"owner_skill_bundles_select","arguments":{"visibility":"private"}});
    assert!(
      dispatch_tool_request(
        owner_selector,
        Arc::new(Mutex::new(SessionSlot::empty())),
        context.clone(),
        None,
        skills_selector.clone(),
        None,
        (BrokerPolicy::PublicOnly, None, None),
      )
      .await
      .is_err(),
      "public dispatch denies owner bundle selection"
    );
    assert!(
      dispatch_skill_protocol_request(
        "resources/read",
        json!({"uri":resource_uri}),
        Arc::new(Mutex::new(SessionSlot::empty())),
        context.clone(),
        skills_selector.clone(),
        BrokerPolicy::PublicOnly,
      )
      .await
      .is_err(),
      "public dispatch denies owner bundle resources"
    );
    let public_access = BrokerAccess {
      policy: BrokerPolicy::PublicOnly,
      session: Arc::new(Mutex::new(SessionSlot::empty())),
      public_generation: None,
      expected_epoch: 0,
      agent: None,
      proposals: None,
    };
    assert!(
      public_access
        .authorize_request(
          "resources/read",
          &json!({"params":{"uri":resource_uri}}),
          Some(&snapshot.commit),
        )
        .is_err(),
      "public policy rejects owner-skill URI before dispatch"
    );

    for index in 0..50 {
      make_bundle("private", &format!("extra-{index:02}"), "active");
    }
    let oversized = dispatch_tool_request(
      json!({"name":"owner_skill_bundles_select","arguments":{"visibility":"private"}}),
      Arc::new(Mutex::new(SessionSlot::empty())),
      context.clone(),
      None,
      skills_selector.clone(),
      None,
      (BrokerPolicy::OwnerVault, None, None),
    )
    .await
    .expect_err("owner bundle catalog exceeding 50 is rejected");
    assert!(oversized.contains("more than 50"));
    let exact = dispatch_tool_request(
      json!({
        "name":"owner_skill_bundles_select",
        "arguments":{"visibility":"private","id":"skill-private-bundle"}
      }),
      Arc::new(Mutex::new(SessionSlot::empty())),
      context.clone(),
      None,
      skills_selector.clone(),
      None,
      (BrokerPolicy::OwnerVault, None, None),
    )
    .await
    .expect("exact ID selection remains available over a large catalog");
    assert_eq!(
      exact.pointer("/structuredContent/skills/0/id").and_then(Value::as_str),
      Some("skill-private-bundle")
    );
    assert_eq!(
      exact
        .pointer("/structuredContent/skills")
        .and_then(Value::as_array)
        .map(Vec::len),
      Some(1)
    );
    let exact_resource_uri = exact
      .pointer("/structuredContent/skills/0/resources/0/uri")
      .and_then(Value::as_str)
      .expect("exact selection returns a readable resource URI")
      .to_owned();
    let exact_read = dispatch_skill_protocol_request(
      "resources/read",
      json!({"uri":exact_resource_uri}),
      Arc::new(Mutex::new(SessionSlot::empty())),
      context.clone(),
      skills_selector.clone(),
      BrokerPolicy::OwnerVault,
    )
    .await
    .expect("exact bundle resource remains readable over a large catalog");
    assert!(exact_read.pointer("/contents/0/text").and_then(Value::as_str).is_some());

    fs::write(&pointer, next_launcher.as_os_str().as_encoded_bytes()).expect("switch owner snapshot pointer");
    assert!(
      dispatch_skill_protocol_request(
        "resources/read",
        json!({"uri":resource_uri}),
        session,
        context.clone(),
        skills_selector.clone(),
        BrokerPolicy::OwnerVault,
      )
      .await
      .is_err(),
      "resource read rejects a snapshot pointer switch after selection"
    );
    let stale_uri = dispatch_skill_protocol_request(
      "resources/read",
      json!({"uri":resource_uri}),
      Arc::new(Mutex::new(SessionSlot::empty())),
      context,
      skills_selector,
      BrokerPolicy::OwnerVault,
    )
    .await
    .expect_err("old owner URI is stale against the active new snapshot");
    assert!(
      stale_uri.starts_with("stale snapshot:"),
      "old URI reports a stale snapshot: {stale_uri}"
    );
  }

  #[tokio::test]
  async fn public_skill_selection_returns_public_summaries_only() {
    let (state_dir, pointer, _) = public_skill_snapshot();
    let session = Arc::new(Mutex::new(SessionSlot::empty()));

    let selected = dispatch_tool_call(
      Value::from(1),
      "skills_select",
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
      "skills_select",
      json!({"id":"skill-check-email"}),
      Arc::clone(&session),
      pointer.clone(),
    )
    .await;
    assert_eq!(filtered.get("result"), selected.get("result"));
    let absent = dispatch_tool_call(
      Value::from(3),
      "skills_select",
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
      json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"skills_select"}}),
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

  #[tokio::test]
  async fn public_skill_selection_with_area_skills_matches_default() {
    let (state_dir, pointer, _) = public_skill_snapshot();
    let session = Arc::new(Mutex::new(SessionSlot::empty()));

    let default_selected = dispatch_tool_call(
      Value::from(1),
      "skills_select",
      json!({}),
      Arc::clone(&session),
      pointer.clone(),
    )
    .await;
    let area_selected = dispatch_tool_call(
      Value::from(2),
      "skills_select",
      json!({"area":"skills"}),
      Arc::clone(&session),
      pointer.clone(),
    )
    .await;
    assert_eq!(area_selected.get("result"), default_selected.get("result"));
    fs::remove_dir_all(state_dir).expect("remove isolated snapshot fixture");
  }

  #[tokio::test]
  async fn public_skill_selection_with_area_rules_selects_rules() {
    let (state_dir, pointer) = temp_snapshot_with_rules();
    let session = Arc::new(Mutex::new(SessionSlot::empty()));

    let selected = dispatch_tool_call(
      Value::from(1),
      "skills_select",
      json!({"area":"rules"}),
      Arc::clone(&session),
      pointer.clone(),
    )
    .await;
    let skills = selected
      .pointer("/result/structuredContent/skills")
      .and_then(Value::as_array)
      .expect("skills array");
    let ids: Vec<_> = skills
      .iter()
      .filter_map(|s| s.get("id").and_then(Value::as_str))
      .collect();
    assert!(ids.contains(&"rule-check-email"));
    assert!(ids.contains(&"rule-format-code"));
    assert!(!ids.contains(&"rule-draft-rule"));
    for skill in skills {
      assert_eq!(skill.get("type").and_then(Value::as_str), Some("rule"));
      assert!(skill.get("scope").is_some());
      assert!(
        skill
          .get("path")
          .and_then(Value::as_str)
          .is_some_and(|p| p.contains("/rules/"))
      );
    }
    fs::remove_dir_all(state_dir).expect("remove isolated snapshot fixture");
  }

  #[tokio::test]
  async fn public_skill_selection_with_invalid_area_rejected() {
    let (state_dir, pointer, _) = public_skill_snapshot();
    let session = Arc::new(Mutex::new(SessionSlot::empty()));

    let result = dispatch_tool_call(
      Value::from(1),
      "skills_select",
      json!({"area":"invalid"}),
      Arc::clone(&session),
      pointer.clone(),
    )
    .await;
    assert!(
      result.get("error").is_some(),
      "invalid area should be rejected: {result:?}"
    );
    fs::remove_dir_all(state_dir).expect("remove isolated snapshot fixture");
  }

  #[tokio::test]
  async fn public_skill_selection_with_area_and_id_filter() {
    let (state_dir, pointer) = temp_snapshot_with_rules();
    let session = Arc::new(Mutex::new(SessionSlot::empty()));

    let selected = dispatch_tool_call(
      Value::from(1),
      "skills_select",
      json!({"area":"rules","id":"rule-format-code"}),
      Arc::clone(&session),
      pointer.clone(),
    )
    .await;
    let skills = selected
      .pointer("/result/structuredContent/skills")
      .and_then(Value::as_array)
      .expect("skills array");
    assert_eq!(skills.len(), 1);
    assert_eq!(skills[0].get("id").and_then(Value::as_str), Some("rule-format-code"));
    fs::remove_dir_all(state_dir).expect("remove isolated snapshot fixture");
  }

  #[tokio::test]
  async fn public_skill_selection_with_version_selects_matching_version() {
    let (state_dir, pointer) = versioned_skill_snapshot();
    let session = Arc::new(Mutex::new(SessionSlot::empty()));

    let selected = dispatch_tool_call(
      Value::from(1),
      "skills_select",
      json!({"id":"skill-versioned","version":"2"}),
      Arc::clone(&session),
      pointer.clone(),
    )
    .await;
    let skills = selected
      .pointer("/result/structuredContent/skills")
      .and_then(Value::as_array)
      .expect("skills array");
    assert_eq!(skills.len(), 1);
    assert_eq!(skills[0].get("id").and_then(Value::as_str), Some("skill-versioned"));
    assert_eq!(skills[0].get("version").and_then(Value::as_str), Some("2"));
    fs::remove_dir_all(state_dir).expect("remove isolated snapshot fixture");
  }

  #[tokio::test]
  async fn public_skill_selection_with_version_does_not_match_other_version() {
    let (state_dir, pointer) = versioned_skill_snapshot();
    let session = Arc::new(Mutex::new(SessionSlot::empty()));

    let selected = dispatch_tool_call(
      Value::from(1),
      "skills_select",
      json!({"id":"skill-versioned","version":"3"}),
      Arc::clone(&session),
      pointer.clone(),
    )
    .await;
    let skills = selected
      .pointer("/result/structuredContent/skills")
      .and_then(Value::as_array)
      .expect("skills array");
    assert_eq!(skills.len(), 0);
    fs::remove_dir_all(state_dir).expect("remove isolated snapshot fixture");
  }

  #[tokio::test]
  async fn public_skill_selection_with_version_without_id_rejected() {
    let (state_dir, pointer, _) = public_skill_snapshot();
    let session = Arc::new(Mutex::new(SessionSlot::empty()));

    let result = dispatch_tool_call(
      Value::from(1),
      "skills_select",
      json!({"version":"1"}),
      Arc::clone(&session),
      pointer.clone(),
    )
    .await;
    assert!(
      result.get("error").is_some(),
      "version without id should be rejected: {result:?}"
    );
    fs::remove_dir_all(state_dir).expect("remove isolated snapshot fixture");
  }

  #[tokio::test]
  async fn public_skill_selection_with_invalid_version_rejected() {
    let (state_dir, pointer, _) = public_skill_snapshot();
    let session = Arc::new(Mutex::new(SessionSlot::empty()));

    let result = dispatch_tool_call(
      Value::from(1),
      "skills_select",
      json!({"id":"skill-check-email","version":"0"}),
      Arc::clone(&session),
      pointer.clone(),
    )
    .await;
    assert!(
      result.get("error").is_some(),
      "invalid version should be rejected: {result:?}"
    );
    fs::remove_dir_all(state_dir).expect("remove isolated snapshot fixture");
  }

  #[tokio::test]
  async fn owner_skill_selection_with_version_selects_matching_version() {
    let (state_dir, pointer) = internal_versioned_skill_snapshot();
    let session = Arc::new(Mutex::new(SessionSlot::empty()));

    let selected = dispatch_tool_call(
      Value::from(1),
      "owner_skills_select",
      json!({"visibility":"internal","id":"skill-versioned","version":"2"}),
      Arc::clone(&session),
      pointer.clone(),
    )
    .await;
    let skills = selected
      .pointer("/result/structuredContent/skills")
      .and_then(Value::as_array)
      .expect("skills array");
    assert_eq!(skills.len(), 1);
    assert_eq!(skills[0].get("id").and_then(Value::as_str), Some("skill-versioned"));
    assert_eq!(skills[0].get("version").and_then(Value::as_str), Some("2"));
    fs::remove_dir_all(state_dir).expect("remove isolated snapshot fixture");
  }

  #[tokio::test]
  async fn owner_skill_selection_with_version_without_id_rejected() {
    let (state_dir, pointer, _) = public_skill_snapshot();
    let session = Arc::new(Mutex::new(SessionSlot::empty()));

    let result = dispatch_tool_call(
      Value::from(1),
      "owner_skills_select",
      json!({"visibility":"internal","version":"1"}),
      Arc::clone(&session),
      pointer.clone(),
    )
    .await;
    assert!(
      result.get("error").is_some(),
      "owner version without id should be rejected: {result:?}"
    );
    fs::remove_dir_all(state_dir).expect("remove isolated snapshot fixture");
  }

  fn internal_versioned_skill_snapshot() -> (PathBuf, PathBuf) {
    let (state_dir, launcher, _) = temp_snapshot();
    let source_root = launcher.parent().expect("snapshot generation").join("source/library");
    fs::create_dir_all(source_root.join("internal/skills")).expect("create internal skills directory");
    let v1 = "---\nid: skill-versioned\ntype: skill\ntitle: Versioned\nvisibility: internal\nlifecycle: active\nstatus: active\ndescription: Versioned skill v1.\ntools: []\nagents: []\nsecrets: []\nversion: 1\n---\n\nVersioned body v1.\n";
    let v2 = v1.replace("version: 1", "version: 2").replace("v1.", "v2.");
    fs::write(source_root.join("internal/skills/versioned-v1.md"), v1).expect("write versioned skill v1");
    fs::write(source_root.join("internal/skills/versioned-v2.md"), v2).expect("write versioned skill v2");
    let pointer = state_dir.join("current-launcher");
    fs::write(&pointer, launcher.as_os_str().as_encoded_bytes()).expect("write active launcher pointer");
    (state_dir, pointer)
  }

  fn versioned_skill_snapshot() -> (PathBuf, PathBuf) {
    let (state_dir, launcher, _) = temp_snapshot();
    let source_root = launcher.parent().expect("snapshot generation").join("source/library");
    fs::create_dir_all(source_root.join("public/skills")).expect("create public skills directory");
    let v1 = "---\nid: skill-versioned\ntype: skill\ntitle: Versioned\nvisibility: public\nlifecycle: active\nstatus: active\ndescription: Versioned skill v1.\ntools: []\nagents: []\nsecrets: []\nversion: 1\n---\n\nVersioned body v1.\n";
    let v2 = v1.replace("version: 1", "version: 2").replace("v1.", "v2.");
    fs::write(source_root.join("public/skills/versioned-v1.md"), v1).expect("write versioned skill v1");
    fs::write(source_root.join("public/skills/versioned-v2.md"), v2).expect("write versioned skill v2");
    let pointer = state_dir.join("current-launcher");
    fs::write(&pointer, launcher.as_os_str().as_encoded_bytes()).expect("write active launcher pointer");
    (state_dir, pointer)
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
        .env("PATH", configuration::external_os("PATH").expect("test PATH is set"))
        .env(configuration::env_key("MCP_CONNECT_TIMEOUT"), "5")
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
    let source_root = state_dir.join(format!("{}fixture/source/library", configuration::MEMORY_PREFIX));
    let bundle = source_root.join("public/skills/sample-bundle");
    fs::create_dir_all(bundle.join("references")).expect("create bundle references");
    fs::create_dir_all(bundle.join("assets")).expect("create bundle assets");
    let sot = json!({
      "id":"skill-sample-bundle","type":"skill","title":"Sample bundle","created":"2026-01-01","modified":"2026-01-01",
      "author":"manual","source_tool":"manual","visibility":"public","lifecycle":"active","tags":[],"version":1,
      "status":"active","tools":[],"agents":[],"secrets":[]
    });
    let meta_json = serde_json::to_string(&sot).expect("encode bundle metadata");
    let meta_json_quoted = serde_json::to_string(&meta_json).expect("quote bundle metadata");
    let skill_source = format!(
      "---\nname: sample-bundle\ndescription: Synthetic bundle for broker delivery.\nmetadata:\n  sot: {meta_json_quoted}\n---\n\nRead the reference.\n"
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
      .expect("complete legacy metadata");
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
    let (broker, launcher) =
      Broker::start(&state_dir, &repository_root(), session, None, None, None).expect("synthetic broker starts");
    let mut client = BrokerWireClient::start(&launcher);

    let initialized = client
      .request(
        1,
        "initialize",
        json!({
          "protocolVersion":"2024-11-05",
          "capabilities":{"extensions":{"io.modelcontextprotocol/skills":{}}},
          "clientInfo":{"name":"wire-test","version":"0.1.0"}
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
    let skill_path = state_dir.join(format!(
      "{}fixture/source/library/public/skills/sample-bundle/SKILL.md",
      configuration::MEMORY_PREFIX
    ));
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
      state_dir.join(format!("{}fixture/snapshot.commit", configuration::MEMORY_PREFIX)),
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
        "skills_select",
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

  async fn materialize_owner_skill_for_test(
    launcher: PathBuf,
    visibility: &'static str,
    name: &'static str,
    destination: PathBuf,
  ) -> StdResult<PathBuf, String> {
    spawn_blocking(move || {
      super::super::skills::materialize_owner_skill_bundle(&launcher, visibility, name, &destination)
    })
    .await
    .expect("owner materialization worker completes")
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
    set_permissions(&output_parent, Permissions::from_mode(0o700)).expect("secure synthetic client skills directory");
    let destination = output_parent.join("sample-bundle");
    let session = Arc::new(Mutex::new(SessionSlot::empty()));
    let (broker, launcher) =
      Broker::start(&state_dir, &repository_root(), session, None, None, None).expect("synthetic broker starts");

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
    manifest_paths.push("skill-registration.json".to_owned());
    manifest_paths.sort();
    assert_eq!(
      actual_paths, manifest_paths,
      "Codex skills destination has exactly the manifest path set plus registration file"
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
  async fn owner_skill_materialization_requires_explicit_visibility_and_keeps_public_default_unchanged() {
    let (state_dir, _pointer) = bundle_skill_snapshot();
    let _cleanup = BrokerStateCleanup(state_dir.clone());
    let source_root = state_dir.join(format!("{}fixture/source/library", configuration::MEMORY_PREFIX));
    let bundle = source_root.join("private/skills/private-bundle");
    fs::create_dir_all(bundle.join("references")).expect("create owner bundle references");
    let metadata = json!({
      "id":"skill-private-bundle","type":"skill","title":"Private bundle","created":"2026-12-10",
      "modified":"2026-12-10","author":"manual","source_tool":"manual","visibility":"private",
      "lifecycle":"active","tags":[],"version":1,"status":"active","tools":[],"agents":[],"secrets":[]
    });
    let encoded = serde_json::to_string(&metadata).expect("encode owner bundle metadata");
    let yaml = serde_json::to_string(&encoded).expect("quote owner bundle metadata");
    fs::write(
      bundle.join("SKILL.md"),
      format!("---\nname: private-bundle\ndescription: Synthetic private bundle.\nmetadata:\n  sot: {yaml}\n---\n\nPrivate synthetic body.\n"),
    )
    .expect("write private bundle root");
    fs::write(bundle.join("references/guide.md"), b"Private synthetic sidecar.\n").expect("write private sidecar");

    let session = Arc::new(Mutex::new(SessionSlot::empty()));
    let (broker, launcher) =
      Broker::start(&state_dir, &repository_root(), session, None, None, None).expect("owner broker starts");
    let parent = state_dir.join("owner-materialized");
    fs::create_dir_all(&parent).expect("create owner destination parent");
    set_permissions(&parent, Permissions::from_mode(0o700)).expect("secure owner destination parent");
    let destination = parent.join("private-bundle");
    let path = materialize_owner_skill_for_test(launcher.clone(), "private", "private-bundle", destination.clone())
      .await
      .expect("explicit private owner skill selection materializes");
    assert_eq!(path, destination);
    assert_eq!(
      fs::read(destination.join("references/guide.md")).expect("read materialized owner sidecar"),
      b"Private synthetic sidecar.\n"
    );
    assert_eq!(
      fs::read(destination.join("SKILL.md")).expect("read materialized owner root"),
      fs::read(bundle.join("SKILL.md")).expect("read source owner root")
    );
    assert!(
      materialize_owner_skill_for_test(launcher.clone(), "public", "private-bundle", parent.join("invalid"))
        .await
        .is_err(),
      "owner materializer rejects implicit or public visibility"
    );
    let public_path = parent.join("sample-bundle");
    materialize_skill_for_test(launcher.clone(), public_path.clone())
      .await
      .expect("existing public materializer still selects the public bundle by default");
    let public_root = fs::read_to_string(public_path.join("SKILL.md")).expect("read public materialized root");
    assert!(public_root.contains("Synthetic bundle for broker delivery."));
    assert!(!public_root.contains("Private synthetic body."));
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
      json!({"identifier":"private/notes/hidden.md","exact_source":true,"expected_snapshot_commit":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}),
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
      "skills_select",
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
      "skills_select",
      json!({}),
      Arc::clone(&session),
      pointer.clone(),
    )
    .await;
    assert_eq!(
      listing.pointer("/error/message").and_then(Value::as_str),
      Some("skill selection failed; check the active public skills metadata")
    );
    let selected = dispatch_tool_call(
      Value::from(2),
      "skills_select",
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

    let new_generation = state_dir.join(format!("{}next", configuration::MEMORY_PREFIX));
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
        "skills_select",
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

  fn temp_snapshot_with_rules() -> (PathBuf, PathBuf) {
    let (state_dir, launcher, _) = temp_snapshot();
    let source_root = launcher.parent().expect("snapshot generation").join("source/library");
    for (name, lifecycle) in [
      ("check-email", "active"),
      ("format-code", "active"),
      ("draft-rule", "draft"),
    ] {
      let path = source_root.join(format!("public/rules/{name}.md"));
      fs::create_dir_all(path.parent().expect("public rules directory")).expect("create public rules directory");
      fs::write(
        &path,
        format!(
          "---\nid: rule-{name}\ntype: rule\ntitle: {}\nsummary: Synthetic rule summary for {name}.\nscope:\n  languages: [rust]\n  paths: [src/]\ncreated: 2026-12-03\nmodified: 2026-12-03\nauthor: manual\nsource_tool: manual\nvisibility: public\nlifecycle: {lifecycle}\nalways: true\nenforced_by: [rustfmt, clippy]\nversion: 1\n---\n\nSynthetic rule body for {name}.\n",
          name.replace('-', " "),
        ),
      )
      .expect("write synthetic public rule");
    }
    let pointer = state_dir.join("current-launcher");
    fs::write(&pointer, launcher.as_os_str().as_encoded_bytes()).expect("write active launcher pointer");
    (state_dir, pointer)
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
        "params":{"name":"skills_select","arguments":{}}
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
        tokens: None,
        agents: None,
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
      json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"rules_select","arguments":{"project":configuration::APP_SLUG}}}),
      json!({"jsonrpc":"2.0","id":8,"method":"tools/call","params":{"name":"bm_search","arguments":{"query":"private","scope":"owner"}},"scope":"owner"}),
      json!({"jsonrpc":"2.0","id":9,"method":"tools/call","params":{"name":"bm_read","arguments":{"identifier":"private/rules/hidden.md"}}}),
      json!({"jsonrpc":"2.0","id":10,"method":"tools/call","params":{"name":"bm_read","arguments":{"identifier":"private/rules/hidden.md","exact_source":true,"expected_snapshot_commit":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}}}),
      json!({"jsonrpc":"2.0","id":11,"method":"tools/call","params":{"name":"bm_read","arguments":{"identifier":"public/skills/check-email.md","exact_source":true,"expected_snapshot_commit":"aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"}}}),
      json!({"jsonrpc":"2.0","id":12,"method":"tools/call","params":{"name":"skills_select","arguments":{}}}),
      json!({"jsonrpc":"2.0","id":13,"method":"tools/call","params":{"name":"skills_select","arguments":{"visibility":"owner"}}}),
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
    assert_eq!(public_tools, ["bm_read", "skills_select"]);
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
        tokens: None,
        agents: None,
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
      [
        "bm_search",
        "bm_read",
        "rules_select",
        "skills_select",
        "owner_skills_select",
        "owner_skill_bundles_select"
      ]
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
        "params":{"name":"rules_select","arguments":{"project":configuration::APP_SLUG,"language":"rust"}}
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
    let (broker, _client) = Broker::start(&state_dir, &root, session, None, None, None)
      .expect("broker should start without selector resources");
    assert!(fs::metadata(&broker.socket).is_ok());
    drop(broker);
    fs::remove_dir_all(state_dir).expect("remove isolated fake state");
  }

  #[allow(clippy::too_many_lines)] // scenario script; steps mirror the shell original
  #[tokio::test]
  async fn existing_stdio_client_reconnects_after_broker_restart() {
    let state_dir = temp_state_dir();
    let session = Arc::new(Mutex::new(SessionSlot::empty()));
    let root = repository_root();
    let (broker, client) =
      Broker::start(&state_dir, &root, Arc::clone(&session), None, None, None).expect("initial broker starts");
    assert!(
      broker
        .socket
        .to_string_lossy()
        .starts_with(&format!("/tmp/{}-mcp-", configuration::APP_SLUG))
    );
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
      Some(format!("{}-vault", configuration::APP_SLUG).as_str())
    );

    drop(broker);
    tokio::task::yield_now().await;
    let (restarted, restarted_client) =
      Broker::start(&state_dir, &root, session, None, None, None).expect("broker restarts in same state directory");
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
    assert_eq!(
      names,
      [
        "bm_search",
        "bm_read",
        "rules_select",
        "skills_select",
        "owner_skills_select",
        "owner_skill_bundles_select"
      ]
    );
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
        .is_some_and(|message| message.contains(
          "Only bm_search, bm_read, rules_select, skills_select, owner_skills_select, and owner_skill_bundles_select"
        ))
    );

    drop(input);
    let _ = process.kill().await;
    let _ = process.wait().await;
    drop(restarted);
    let _ = fs::remove_dir_all(state_dir);
  }

  /// The trusted public verifier walks the manifest output's ancestry to `/`
  /// and rejects mount-boundary crossings, so fixture state must not live on
  /// a mount detached from the root filesystem (a tmpfs `/tmp`, for example).
  /// Short bases are preferred because fixtures also bind Unix sockets whose
  /// paths stop at 107 bytes.
  fn mount_clean_test_base() -> PathBuf {
    let candidates = [
      PathBuf::from("/var/tmp"),
      std::env::temp_dir(),
      PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("../../target/test-fixtures"),
    ];
    for candidate in &candidates {
      if fs::create_dir_all(candidate).is_err() {
        continue;
      }
      if ancestry_reaches_root_without_crossing_mount(candidate) {
        return candidate.clone();
      }
    }
    candidates[1].clone()
  }

  fn ancestry_reaches_root_without_crossing_mount(start: &Path) -> bool {
    use std::os::unix::fs::MetadataExt;
    let Ok(mut current) = fs::metadata(start) else {
      return false;
    };
    let mut dir = start.to_path_buf();
    loop {
      let parent = dir.join("..");
      let Ok(parent_metadata) = fs::metadata(&parent) else {
        return false;
      };
      if parent_metadata.dev() != current.dev() {
        return false;
      }
      if (parent_metadata.dev(), parent_metadata.ino()) == (current.dev(), current.ino()) {
        return true;
      }
      current = parent_metadata;
      dir = parent;
    }
  }

  fn temp_state_dir() -> PathBuf {
    static NEXT_ID: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
    let id = NEXT_ID.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let path = mount_clean_test_base().join(format!("sot broker test {} {id}", std::process::id()));
    fs::create_dir(&path).expect("create isolated test state");
    set_permissions(&path, Permissions::from_mode(0o700)).expect("secure isolated test state");
    path
  }

  #[cfg(target_os = "linux")]
  #[tokio::test]
  async fn openbot_listener_checks_grant_for_each_connection_and_after_restart() {
    async fn request(socket: &Path) -> Option<Value> {
      let mut stream = UnixStream::connect(socket).await.expect("connect to test socket");
      let _ = stream
        .write_all(b"{\"jsonrpc\":\"2.0\",\"id\":1,\"method\":\"initialize\",\"params\":{}}\n")
        .await;
      let _ = stream.shutdown().await;
      let mut response = Vec::new();
      let _ = stream.read_to_end(&mut response).await;
      serde_json::from_slice(&response).ok()
    }

    let state_dir = temp_state_dir();
    let session = Arc::new(Mutex::new(SessionSlot::empty()));
    let owner_socket = socket_path(&state_dir).expect("owner socket path");
    let start = || {
      start_openbot_listener(
        &state_dir,
        &owner_socket,
        Arc::clone(&session),
        state_dir.join("current-launcher"),
        (None, None, None),
        || Ok(geteuid().as_raw()),
      )
      .expect("start OpenBot listener")
    };
    let listener = start();
    let socket = listener.socket.clone();
    assert!(request(&socket).await.is_none());
    let wrong_uid = geteuid().as_raw().wrapping_add(1);
    super::super::openbot_grant::grant(&state_dir, wrong_uid).expect("grant a different test account");
    assert!(request(&socket).await.is_none());
    super::super::openbot_grant::revoke(&state_dir).expect("revoke different test account");
    super::super::openbot_grant::grant(&state_dir, geteuid().as_raw()).expect("grant test account");
    assert!(
      request(&socket)
        .await
        .and_then(|value| value.get("result").cloned())
        .is_some()
    );
    drop(listener);
    let listener = start();
    let socket = listener.socket.clone();
    assert!(
      request(&socket)
        .await
        .and_then(|value| value.get("result").cloned())
        .is_some()
    );
    drop(listener);
    let wrong_account = start_openbot_listener(
      &state_dir,
      &owner_socket,
      Arc::clone(&session),
      state_dir.join("current-launcher"),
      (None, None, None),
      || Ok(geteuid().as_raw().wrapping_add(1)),
    )
    .expect("start listener with a different account identity");
    assert!(request(&wrong_account.socket).await.is_none());
    drop(wrong_account);
    let listener = start();
    let socket = listener.socket.clone();
    super::super::openbot_grant::revoke(&state_dir).expect("revoke test account");
    assert!(request(&socket).await.is_none());
    drop(listener);
    fs::remove_dir(owner_socket.parent().expect("owner socket directory")).expect("remove owner fixture directory");
    fs::remove_dir_all(state_dir).expect("remove isolated state");
  }

  fn repository_root() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR"))
      .join("../..")
      .canonicalize()
      .expect("resolve repository root")
  }

  fn selector_resources() -> (Option<PathBuf>, Option<PathBuf>, Option<PathBuf>) {
    let root = repository_root();
    let selector = None;
    (selector, None, Some(root.join("build/rule-projects.json")))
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

  fn write_secret_skill_fixture(
    state_dir: &Path,
    launcher: &Path,
    name: &str,
    title: &str,
    description: &str,
    secrets_list: &str,
  ) {
    let source_root = launcher.parent().expect("snapshot generation").join("source/library");
    let public_path = source_root.join(format!("public/skills/{name}.md"));
    fs::create_dir_all(public_path.parent().expect("public skill directory")).expect("create public skill directory");
    fs::write(
      &public_path,
      format!(
        "---\nid: skill-{name}\ntype: skill\ntitle: {title}\ncreated: 2026-12-03\nmodified: 2026-12-03\nauthor: manual\nsource_tool: manual\nvisibility: public\nlifecycle: active\nstatus: active\ndescription: {description}\ntools: []\nagents: []\nsecrets: [{secrets_list}]\nversion: 1\n---\n\nBody.\n",
      ),
    )
    .expect("write synthetic secret skill fixture");
    let pointer = state_dir.join("current-launcher");
    fs::write(&pointer, launcher.as_os_str().as_encoded_bytes()).expect("write active launcher pointer");
  }

  #[tokio::test]
  async fn skill_selection_rejects_secret_like_value_in_title() {
    let (state_dir, launcher, _source_path) = temp_snapshot();
    write_secret_skill_fixture(
      &state_dir,
      &launcher,
      "secret-title",
      &("ghp_".to_owned() + &"x".repeat(24)),
      "A skill with a secret-like title.",
      "",
    );
    let pointer = state_dir.join("current-launcher");
    let session = Arc::new(Mutex::new(SessionSlot::empty()));
    let (selector, skills_selector, project_map) = selector_resources();

    let result = dispatch(
      json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"skills_select","arguments":{}}}),
      session,
      pointer,
      selector,
      skills_selector,
      project_map,
    )
    .await;

    assert!(
      result.as_ref().and_then(|v| v.get("error")).is_some(),
      "skill with secret-like title should fail selection: {result:?}"
    );
    fs::remove_dir_all(state_dir).expect("remove isolated state fixture");
  }

  #[tokio::test]
  async fn skill_selection_rejects_secret_like_value_in_description() {
    let (state_dir, launcher, _source_path) = temp_snapshot();
    write_secret_skill_fixture(
      &state_dir,
      &launcher,
      "secret-desc",
      "Check Email",
      &("ghp_".to_owned() + &"y".repeat(24)),
      "",
    );
    let pointer = state_dir.join("current-launcher");
    let session = Arc::new(Mutex::new(SessionSlot::empty()));
    let (selector, skills_selector, project_map) = selector_resources();

    let result = dispatch(
      json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"skills_select","arguments":{}}}),
      session,
      pointer,
      selector,
      skills_selector,
      project_map,
    )
    .await;

    assert!(
      result.as_ref().and_then(|v| v.get("error")).is_some(),
      "skill with secret-like description should fail selection: {result:?}"
    );
    fs::remove_dir_all(state_dir).expect("remove isolated state fixture");
  }

  #[tokio::test]
  async fn skill_selection_accepts_secret_identifiers_in_secrets_list() {
    let (state_dir, launcher, _source_path) = temp_snapshot();
    write_secret_skill_fixture(
      &state_dir,
      &launcher,
      "secret-identifiers",
      "Check Email",
      "Read mail safely.",
      "GMAIL_TOKEN, IMAP_PASSWORD",
    );
    let pointer = state_dir.join("current-launcher");
    let session = Arc::new(Mutex::new(SessionSlot::empty()));
    let (selector, skills_selector, project_map) = selector_resources();

    let result = dispatch(
      json!({"jsonrpc":"2.0","id":1,"method":"tools/call","params":{"name":"skills_select","arguments":{}}}),
      session,
      pointer,
      selector,
      skills_selector,
      project_map,
    )
    .await;

    assert!(
      result.as_ref().and_then(|v| v.get("error")).is_none(),
      "skill with secret identifiers only should succeed: {result:?}"
    );
    assert_eq!(
      result
        .as_ref()
        .and_then(|v| v.pointer("/result/structuredContent/skills/0/id"))
        .and_then(Value::as_str),
      Some("skill-secret-identifiers"),
    );
    fs::remove_dir_all(state_dir).expect("remove isolated state fixture");
  }
}
