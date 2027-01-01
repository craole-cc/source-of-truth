#[allow(unused_imports)]
#[rustfmt::skip]
use crate::__internal::prelude::*;
#[cfg(target_os = "linux")]
use web_shared::content::ConnectClientPhase;
use {
  super::{
    MAX_QUERY_BYTES,
    MAX_RESULTS,
    broker::Broker,
    connect::validate_broker_tool_list,
    mcp::{
      McpSession,
      SessionIdentity,
      SessionSlot,
      parse_search_results,
    },
    proposals::ProposalService,
    snapshot::{
      acquire_state_lock,
      canonicalize_candidate,
      check_state_owner,
      cleanup_generations,
      cleanup_new_generations,
      command_exists,
      concise_error,
      configured_state_dir,
      generation_directories,
      restore_snapshot,
      set_private_permissions,
      snapshot_commit,
    },
  },
  api::{
    Role,
    grants::{
      Access,
      GrantStore,
      GrantTarget,
    },
  },
  content::working::{
    Error as WorkingError,
    SaveError,
    VaultLocation,
    create_entry,
    delete_entry,
    overlay_paths,
    read_entry,
    save_entry,
    search_paths,
    set_visibility as set_entry_visibility,
  },
  web_shared::content::{
    ConnectClient,
    ConnectClientStatus,
    LocalServicePhase,
    LocalServiceStatus,
  },
};

/// Owner-facing, read-only and mutation-aware vault service.
///
/// Rule selection uses the shared Rust selector in a bounded worker and does not depend on the executable embedding
/// this service. At most one selector worker runs at a time. If selection does not finish within five seconds, it fails
/// closed; its scan may finish in the background, and its result is discarded. A filesystem call that never returns
/// can hold the worker gate indefinitely, leaving further rule selection unavailable in this process.
#[derive(Clone)]
pub struct VaultService {
  state: Arc<Mutex<State>>,
  /// Config file the service was started with, if any: credential
  /// stores (tokens §4.1, invites/sessions §5.2) resolve beside it,
  /// exactly where the HTTP layer and the CLI look for them.
  config: Option<PathBuf>,
  root: PathBuf,
  vault: VaultLocation,
  /// Additional vault sources (§6 D3): named vaults searched and
  /// read beside the canonical one, resolved from the same
  /// configuration selection at startup.
  sources: Vec<(String, VaultLocation)>,
  /// Why source resolution failed, when it did. The canonical
  /// vault keeps serving regardless (§6 D3), and the failure
  /// surfaces through `status().last_error`.
  sources_error: Option<String>,
  vault_error: Option<Arc<ConfigurationError>>,
  state_dir: PathBuf,
  helper: PathBuf,
  basic_memory: OsString,
  model_cache_seed: Option<PathBuf>,
  startup_error: Option<String>,
  broker_error: Option<String>,
  session: Arc<Mutex<SessionSlot>>,
  edit_lock: Arc<Mutex<()>>,
  _state_lock: Option<Arc<File>>,
  broker: Option<Arc<Broker>>,
  broker_client: Option<PathBuf>,
}

struct State {
  status: Status,
  launcher: Option<PathBuf>,
  launcher_validated: bool,
  work: RefreshWork,
  initial_started: bool,
  recent_search: Option<IndexedSearch>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum RefreshWork {
  Idle,
  Running,
  Pending,
}

struct IndexedSearch {
  query: String,
  limit: usize,
  results: Vec<Hit>,
}

struct Prepared {
  launcher: PathBuf,
  commit: String,
  session: McpSession,
}

fn validate_state_path(state_dir: &Path, root: &Path, vault: &VaultLocation) -> Result<()> {
  if root.starts_with(state_dir)
    || state_dir.starts_with(root.join(".git"))
    || state_dir.starts_with(&vault.dir)
    || vault.dir.starts_with(state_dir)
    || (vault.git != root && (state_dir.starts_with(&vault.git) || vault.git.starts_with(state_dir)))
  {
    return Err(Error::VaultStateSeparate);
  }
  Ok(())
}

fn setup_paths(root: &Path, vault: &VaultLocation) -> Result<(PathBuf, PathBuf, PathBuf, Arc<File>)> {
  let root = root
    .canonicalize()
    .map_err(|source| Error::VaultRootResolve { source })?;
  let mut state_dir = configured_state_dir(&root)?;
  if !state_dir.is_absolute() {
    state_dir = env::current_dir()
      .map_err(|source| Error::VaultCurrentDirectory { source })?
      .join(state_dir);
  }
  if fs::symlink_metadata(&state_dir).is_ok_and(|metadata| metadata.file_type().is_symlink()) {
    return Err(Error::VaultStateSymlink);
  }
  let state_dir = canonicalize_candidate(&state_dir)?;
  validate_state_path(&state_dir, &root, vault)?;
  fs::create_dir_all(&state_dir).map_err(|source| Error::VaultStateIo {
    operation: "could not create the vault state directory",
    path: state_dir.clone(),
    source,
  })?;
  if fs::symlink_metadata(&state_dir)
    .map_err(|source| Error::VaultStateIo {
      operation: "could not inspect the vault state directory",
      path: state_dir.clone(),
      source,
    })?
    .file_type()
    .is_symlink()
  {
    return Err(Error::VaultStateSymlink);
  }
  let state_dir = state_dir.canonicalize().map_err(|source| Error::VaultStateIo {
    operation: "could not resolve the vault state directory",
    path: state_dir.clone(),
    source,
  })?;
  validate_state_path(&state_dir, &root, vault)?;
  check_state_owner(&state_dir, &root)?;
  set_private_permissions(&state_dir)?;
  let state_lock = Arc::new(acquire_state_lock(&state_dir)?);
  let helper =
    configuration::env_os("AGENT_MIRROR_SCRIPT").map_or_else(|| root.join("build/agent-mirror.sh"), PathBuf::from);
  if !helper.is_file() {
    return Err(Error::VaultHelperMissing { path: helper });
  }
  Ok((root, state_dir, helper, state_lock))
}

impl VaultService {
  /// Construct the service using the selected environment configuration.
  pub fn new(root: PathBuf) -> Self {
    Self::with_config(root, None)
  }

  /// Construct the service without waiting for setup. The first status query
  /// starts preparation, so unrelated pages do not trigger model downloads.
  pub fn with_config(root: PathBuf, config: Option<&Path>) -> Self {
    let (vault, vault_error) = match VaultLocation::resolve(&root, config) {
      Ok(vault) => (vault, None),
      Err(error) => (VaultLocation::fallback(&root), Some(Arc::new(error))),
    };
    let setup = vault_error.as_ref().map_or_else(
      || setup_paths(&root, &vault).map_err(|error| error.web_message()),
      |error| Err(error.to_string()),
    );
    let (root, state_dir, helper, state_lock, startup_error) = match setup {
      Ok((root, state_dir, helper, lock)) => (root, state_dir, helper, Some(lock), None),
      Err(error) => (root, PathBuf::new(), PathBuf::new(), None, Some(error)),
    };
    let basic_memory = configuration::env_os("BASIC_MEMORY").unwrap_or_else(|| {
      if command_exists("basic-memory") {
        OsString::from("basic-memory")
      } else {
        configuration::external_os("HOME").map_or_else(
          || OsString::from("basic-memory"),
          |home| PathBuf::from(home).join(".local/bin/basic-memory").into_os_string(),
        )
      }
    });
    let model_cache_seed = configuration::external_os("PRJ_MODEL_CACHE_SEED").map(PathBuf::from);
    let session = Arc::new(Mutex::new(SessionSlot::empty()));
    let (broker, broker_client, broker_error) =
      start_broker(&root, &state_dir, startup_error.is_none(), config, Arc::clone(&session));
    let (sources, sources_error) = match configuration::resolve_sources_with_config(&root, config) {
      Ok(resolved) => (
        resolved
          .into_iter()
          .map(|(name, located)| (name, VaultLocation::from_configuration(&located)))
          .collect(),
        None,
      ),
      Err(error) => (Vec::new(), Some(error.to_string())),
    };
    let restored = restore_snapshot(&state_dir);
    let initial_status = match restored.as_ref() {
      Some((_, commit)) => Status {
        phase: Phase::SettingUp,
        ready: false,
        last_error: None,
        source_commit: Some(commit.clone()),
      },
      None => Status {
        phase: Phase::SettingUp,
        ready: false,
        last_error: None,
        source_commit: None,
      },
    };
    Self {
      state: Arc::new(Mutex::new(State {
        status: if startup_error.is_some() {
          Status {
            phase: Phase::Failed,
            ready: false,
            last_error: startup_error.clone(),
            source_commit: None,
          }
        } else {
          initial_status
        },
        launcher: restored.map(|(launcher, _)| launcher),
        launcher_validated: false,
        work: RefreshWork::Idle,
        initial_started: false,
        recent_search: None,
      })),
      config: config.map(Path::to_path_buf),
      root,
      vault,
      sources,
      sources_error,
      vault_error,
      state_dir,
      helper,
      basic_memory,
      model_cache_seed,
      startup_error,
      broker_error,
      session,
      edit_lock: Arc::new(Mutex::new(())),
      _state_lock: state_lock,
      broker,
      broker_client,
    }
  }

  fn schedule_refresh(&self, initial: bool) -> StdResult<(), String> {
    {
      let mut state = self.state.lock().map_err(|poisoned| {
        drop(poisoned);
        Error::LockPoisoned {
          resource: "vault status",
        }
        .web_message()
      })?;
      if let Some(error) = &self.startup_error {
        state.status.phase = Phase::Failed;
        state.status.ready = state.launcher.is_some();
        state.status.last_error = Some(error.clone());
        return Ok(());
      }
      if state.work != RefreshWork::Idle {
        if !initial {
          state.work = RefreshWork::Pending;
        }
        return Ok(());
      }
      if initial && state.initial_started {
        return Ok(());
      }
      state.work = RefreshWork::Running;
      state.initial_started = true;
      state.status.phase = if state.launcher.is_some() {
        Phase::Refreshing
      } else {
        Phase::SettingUp
      };
      state.status.ready = state.launcher_validated;
      state.status.last_error = None;
    }
    let service = self.clone();
    tokio::spawn(async move {
      let mut first = initial;
      loop {
        let outcome = service.prepare_snapshot(first).await;
        let next = service.clone();
        if !tokio::task::spawn_blocking(move || next.finish_refresh(outcome))
          .await
          .unwrap_or(false)
        {
          break;
        }
        first = false;
      }
    });
    Ok(())
  }

  fn finish_refresh(&self, outcome: StdResult<Prepared, String>) -> bool {
    let outcome = outcome.and_then(|prepared| {
      self
        .install_snapshot(prepared, true)
        .map_err(|error| error.web_message())
    });
    if let Ok(mut state) = self.state.lock() {
      if let Err(error) = outcome {
        state.status.phase = Phase::Failed;
        state.status.ready = state.launcher_validated;
        state.status.last_error = Some(error);
      }
      if state.work == RefreshWork::Pending {
        state.work = RefreshWork::Running;
        state.status.phase = if state.launcher_validated {
          Phase::Refreshing
        } else {
          Phase::SettingUp
        };
        state.status.last_error = None;
        return true;
      }
      state.work = RefreshWork::Idle;
    }
    false
  }

  fn install_snapshot(&self, prepared: Prepared, finished: bool) -> Result<()> {
    let Prepared {
      launcher,
      commit,
      session,
    } = prepared;
    let pending_pointer = prepare_launcher_pointer(&self.state_dir, &launcher)?;
    let mut active = self.session.lock().map_err(|poisoned| {
      drop(poisoned);
      Error::LockPoisoned {
        resource: "vault session",
      }
    })?;
    let mut state = self.state.lock().map_err(|poisoned| {
      drop(poisoned);
      Error::LockPoisoned {
        resource: "vault status",
      }
    })?;
    pending_pointer.publish(&self.state_dir.join("current-launcher"))?;
    let retired = active.session.replace(session);
    active.identity = Some(SessionIdentity::new(&launcher, &commit));
    state.launcher = Some(launcher.clone());
    state.launcher_validated = true;
    state.status.phase = if finished && state.work != RefreshWork::Pending {
      Phase::Ready
    } else {
      Phase::Refreshing
    };
    state.status.ready = true;
    state.status.source_commit = Some(commit);
    state.status.last_error = None;
    state.recent_search = None;
    drop(state);
    drop(active);
    drop(retired);
    if finished && let Some(generation) = launcher.parent() {
      let _ = cleanup_generations(&self.state_dir, generation);
    }
    Ok(())
  }

  #[cfg(test)]
  pub(super) fn test_with_public_session(
    root: PathBuf,
    state_dir: PathBuf,
    launcher: PathBuf,
    commit: String,
    session: Arc<Mutex<SessionSlot>>,
  ) -> Self {
    Self {
      config: None,
      state: Arc::new(Mutex::new(State {
        status: Status {
          phase: Phase::Ready,
          ready: true,
          last_error: None,
          source_commit: Some(commit),
        },
        launcher: Some(launcher),
        launcher_validated: true,
        work: RefreshWork::Idle,
        initial_started: true,
        recent_search: None,
      })),
      vault: VaultLocation::fallback(&root),
      sources: Vec::new(),
      sources_error: None,
      vault_error: None,
      root,
      state_dir,
      helper: PathBuf::new(),
      basic_memory: OsString::new(),
      model_cache_seed: None,
      startup_error: None,
      broker_error: None,
      session,
      edit_lock: Arc::new(Mutex::new(())),
      _state_lock: None,
      broker: None,
      broker_client: None,
    }
  }

  #[cfg(test)]
  pub(super) fn test_refresh_public_session(
    &self,
    launcher: PathBuf,
    commit: String,
    session: McpSession,
  ) -> StdResult<(), String> {
    self
      .install_snapshot(
        Prepared {
          launcher,
          commit,
          session,
        },
        true,
      )
      .map_err(|error| error.web_message())
  }

  async fn prepare_snapshot(&self, initial: bool) -> StdResult<Prepared, String> {
    if initial && let Some(snapshot) = self.reuse_current_snapshot().await? {
      return Ok(snapshot);
    }
    let before = generation_directories(&self.state_dir);
    let outcome = async {
      let stdout = self.run_helper().await.map_err(|error| error.web_message())?;
      self.activate_snapshot(&stdout).await
    }
    .await;
    if outcome.is_err() {
      cleanup_new_generations(&self.state_dir, &before);
    }
    outcome
  }

  async fn reuse_current_snapshot(&self) -> StdResult<Option<Prepared>, String> {
    let Some((launcher, commit)) = restore_snapshot(&self.state_dir) else {
      return Ok(None);
    };
    let Ok(session) = connect_snapshot(launcher.clone()).await else {
      return Ok(None);
    };
    let current = self.current_head().await.as_deref() == Some(commit.as_str());
    let prepared = Prepared {
      launcher,
      commit,
      session,
    };
    if current {
      return Ok(Some(prepared));
    }
    let service = self.clone();
    tokio::task::spawn_blocking(move || service.install_snapshot(prepared, false))
      .await
      .map_err(|source| {
        Error::TaskFailed {
          task: "vault snapshot restore",
          source,
        }
        .web_message()
      })?
      .map_err(|error| error.web_message())?;
    Ok(None)
  }

  async fn run_helper(&self) -> Result<String> {
    let mut command = tokio::process::Command::new("sh");
    command
      .arg(&self.helper)
      .arg("--vault-root")
      .arg(&self.vault.dir)
      .arg(&self.state_dir)
      .arg(&self.basic_memory)
      .current_dir(&self.root)
      .env(configuration::env_key("VAULT_ROOT"), &self.vault.dir)
      .env("PRJ_MEMORY_PREFIX", configuration::MEMORY_PREFIX);
    let reused_seed = self.model_cache_seed.clone().or_else(|| self.previous_model_cache());
    if let Some(seed) = reused_seed.as_ref() {
      command.arg(seed);
    }
    command.kill_on_drop(true);
    let output = match tokio::time::timeout(Duration::from_mins(20), command.output()).await {
      Ok(Ok(output)) => output,
      Ok(Err(source)) => return Err(Error::VaultMirrorSpawn { source }),
      Err(_) => return Err(Error::VaultMirrorTimeout),
    };
    let stdout = String::from_utf8_lossy(&output.stdout);
    if !output.status.success() {
      let stderr = String::from_utf8_lossy(&output.stderr);
      return Err(Error::VaultMirrorFailed {
        detail: concise_error(&stderr, &stdout),
      });
    }
    Ok(stdout.into_owned())
  }

  async fn activate_snapshot(&self, stdout: &str) -> StdResult<Prepared, String> {
    let launcher = stdout
      .lines()
      .find_map(|line| line.strip_prefix("MCP launcher: "))
      .map(PathBuf::from)
      .ok_or_else(|| Error::VaultMirrorLauncherMissing.web_message())?;
    let commit =
      snapshot_commit(&self.state_dir, &launcher).ok_or_else(|| Error::VaultSnapshotUnknownLauncher.web_message())?;
    let session = connect_snapshot(launcher.clone()).await?;
    Ok(Prepared {
      launcher,
      commit,
      session,
    })
  }

  fn previous_model_cache(&self) -> Option<PathBuf> {
    let launcher = restore_snapshot(&self.state_dir)?.0;
    let cache = launcher.parent()?.join("model-cache");
    cache.is_dir().then_some(cache)
  }

  /// Every location an entry id may live in, canonical first,
  /// then the named sources in configuration order (§6 D3).
  fn entry_locations(&self) -> Vec<(Option<String>, VaultLocation)> {
    let mut locations = vec![(None, self.vault.clone())];
    locations.extend(
      self
        .sources
        .iter()
        .map(|(name, location)| (Some(name.clone()), location.clone())),
    );
    locations
  }

  /// The location a draft targets: the canonical vault by default
  /// (or when named `canonical`), the named source otherwise (§6 D3).
  fn location_for(&self, source: Option<&str>) -> StdResult<(Option<String>, VaultLocation), ApiError> {
    match source {
      None => Ok((None, self.vault.clone())),
      Some(name) if name == configuration::CANONICAL_SOURCE => Ok((None, self.vault.clone())),
      Some(name) => self
        .sources
        .iter()
        .find(|(candidate, _)| candidate == name)
        .map_or_else(
          || Err(ApiError::validation(format!("unknown vault source '{name}'"))),
          |(name, location)| Ok((Some(name.clone()), location.clone())),
        ),
    }
  }

  fn search_working(&self, query: &str, limit: usize, source: Option<&str>) -> StdResult<Vec<Hit>, String> {
    let mut results = Vec::new();
    // The indexed snapshot exists for the canonical vault only;
    // secondary sources contribute working-tree hits (§6 D3).
    if source.is_none() || source == Some(configuration::CANONICAL_SOURCE) {
      let indexed = self.search_index(query, limit);
      let commit = indexed.as_ref().map(|(commit, _)| commit.as_str());
      let paths = overlay_paths(&self.vault, commit).map_err(|error| error.to_string())?;
      results.extend(search_paths(&self.vault, &paths, query));
      if let Some((_, indexed)) = indexed {
        results.extend(indexed.into_iter().filter(|hit| !paths.contains(hit.id.as_str())));
      }
    }
    for (name, location) in &self.sources {
      if let Some(wanted) = source
        && wanted != name
      {
        continue;
      }
      let paths = overlay_paths(location, None).map_err(|error| error.to_string())?;
      for mut hit in search_paths(location, &paths, query) {
        hit.source = Some(name.clone());
        results.push(hit);
      }
    }
    results.truncate(limit);
    Ok(results)
  }

  fn search_index(&self, query: &str, limit: usize) -> Option<(String, Vec<Hit>)> {
    {
      let state = self.state.lock().ok()?;
      if let Some(recent) = &state.recent_search
        && recent.query == query
        && recent.limit == limit
      {
        return Some((state.status.source_commit.clone()?, recent.results.clone()));
      }
    }
    let mut active = self.session.try_lock().ok()?;
    let (launcher, commit) = {
      let state = self.state.lock().ok()?;
      if !state.launcher_validated {
        return None;
      }
      (state.launcher.clone()?, state.status.source_commit.clone()?)
    };
    if snapshot_commit(&self.state_dir, &launcher).as_deref() != Some(commit.as_str()) {
      return None;
    }
    match active.identity.as_ref() {
      Some(identity) if !identity.matches(&launcher, &commit) => return None,
      Some(_) => {}
      None if active.session.is_some() => return None,
      None => active.identity = Some(SessionIdentity::new(&launcher, &commit)),
    }
    if active.session.is_none() {
      active.session = McpSession::connect(&launcher).ok();
    }
    let arguments = json!({
      "query": query,
      "page": 1,
      "page_size": limit,
      "mode": "text",
      "output_format": "json",
      "project": "sot-fixtures"
    });
    let results = active
      .session
      .as_ref()?
      .call_tool("bm_search", &arguments)
      .and_then(|response| parse_search_results(&response, limit))
      .ok();
    if results.is_none() {
      active.session = None;
    } else if let Some(results) = &results
      && let Ok(mut state) = self.state.lock()
    {
      state.recent_search = Some(IndexedSearch {
        query: query.to_owned(),
        limit,
        results: results.clone(),
      });
    }
    drop(active);
    results.map(|results| (commit, results))
  }

  async fn current_head(&self) -> Option<String> {
    let mut command = tokio::process::Command::new("git");
    command
      .args(["rev-parse", "HEAD"])
      .current_dir(&self.vault.git)
      .kill_on_drop(true);
    let output = tokio::time::timeout(Duration::from_secs(5), command.output())
      .await
      .ok()?
      .ok()?;
    output
      .status
      .success()
      .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
  }
}

/// Reads an entry from the first location that holds it, stamping
/// the owning source (§6 D3): the canonical vault shadows
/// same-path entries in secondary sources.
fn read_from_locations(locations: &[(Option<String>, VaultLocation)], path: &str) -> StdResult<Entry, WorkingError> {
  for (name, location) in locations {
    match read_entry(location, path) {
      Ok(mut entry) => {
        entry.source.clone_from(name);
        return Ok(entry);
      }
      Err(WorkingError::EntryNotFound) => {}
      Err(other) => return Err(other),
    }
  }
  Err(WorkingError::EntryNotFound)
}

/// Maps a working-tree failure onto the stable API errors (§3.4).
fn store_error(error: WorkingError) -> ApiError {
  match error {
    WorkingError::EntryNotFound => ApiError::not_found(),
    other => ApiError::internal(other.to_string()),
  }
}

/// Maps save-time failures: revision conflicts carry the current
/// revision so a client can re-read and reconcile (§3.6).
fn store_save_error(error: SaveError) -> ApiError {
  match error {
    SaveError::Conflict { current_revision, .. } => ApiError::conflict(format!(
      "the entry changed since it was opened; current revision is {current_revision}"
    )),
    SaveError::Operation(WorkingError::EntryNotFound) => ApiError::not_found(),
    SaveError::Operation(other) => ApiError::internal(other.to_string()),
  }
}

impl Store for VaultService {
  fn search(&self, _principal: &Principal, query: Query) -> VaultFuture<'_, StdResult<Vec<Hit>, ApiError>> {
    if let Some(error) = &self.vault_error {
      return Box::pin(std::future::ready(Err(ApiError::internal(error.to_string()))));
    }
    if query.q.trim().is_empty() || query.q.len() > MAX_QUERY_BYTES || query.q.contains('\0') {
      let message = Error::SearchQueryInvalid { max: MAX_QUERY_BYTES }.web_message();
      return Box::pin(std::future::ready(Err(ApiError::validation(message))));
    }
    let limit = query.limit;
    let q = query.q;
    let source = query.source;
    if let Some(name) = source.as_deref()
      && name != configuration::CANONICAL_SOURCE
      && !self.sources.iter().any(|(candidate, _)| candidate == name)
    {
      return Box::pin(std::future::ready(Err(ApiError::validation(format!(
        "unknown vault source '{name}'"
      )))));
    }
    let service = self.clone();
    Box::pin(async move {
      tokio::task::spawn_blocking(move || service.search_working(&q, limit.clamp(1, MAX_RESULTS), source.as_deref()))
        .await
        .map_err(|source| {
          ApiError::internal(
            Error::TaskFailed {
              task: "vault search",
              source,
            }
            .web_message(),
          )
        })?
        .map_err(ApiError::internal)
    })
  }

  fn read(&self, _principal: &Principal, id: EntryId) -> VaultFuture<'_, StdResult<Entry, ApiError>> {
    if let Some(error) = &self.vault_error {
      return Box::pin(std::future::ready(Err(ApiError::internal(error.to_string()))));
    }
    let locations = self.entry_locations();
    let path = id.into_string();
    Box::pin(async move {
      let entry = tokio::task::spawn_blocking(move || read_from_locations(&locations, &path))
        .await
        .map_err(|source| {
          ApiError::internal(
            Error::TaskFailed {
              task: "vault read",
              source,
            }
            .web_message(),
          )
        })?
        .map_err(store_error)?;
      Ok(entry)
    })
  }

  fn save(&self, _principal: &Principal, draft: Draft) -> VaultFuture<'_, StdResult<Entry, ApiError>> {
    if let Some(error) = &self.vault_error {
      return Box::pin(std::future::ready(Err(ApiError::internal(error.to_string()))));
    }
    let (source_name, vault) = match self.location_for(draft.source.as_deref()) {
      Ok(pair) => pair,
      Err(error) => return Box::pin(std::future::ready(Err(error))),
    };
    let locations = self.entry_locations();
    let edit_lock = Arc::clone(&self.edit_lock);
    let path = draft.id.into_string();
    let body = draft.body;
    let revision = draft.revision;
    let base = draft.base;
    let visibility = draft.visibility;
    Box::pin(async move {
      tokio::task::spawn_blocking(move || {
        let _guard = edit_lock.lock().map_err(|poisoned| {
          drop(poisoned.into_inner());
          ApiError::internal(Error::LockPoisoned { resource: "vault edit" }.web_message())
        })?;
        // An update that names no source lands where the entry
        // lives (§6 D3): PUT carries no source, so resolve the
        // owning location instead of assuming the canonical vault.
        let updating = revision.is_some();
        let (source_name, vault) = if updating && source_name.is_none() {
          locations
            .iter()
            .find(|(_, loc)| read_entry(loc, &path).is_ok())
            .map_or((source_name, vault), |(name, loc)| (name.clone(), loc.clone()))
        } else {
          (source_name, vault)
        };
        let outcome = revision.map_or_else(
          || create_entry(&vault, &path, &body, visibility),
          |revision| save_entry(&vault, &path, revision.as_str(), &body, base.as_deref()),
        );
        outcome
          .map(|mut outcome| {
            outcome.entry.source.clone_from(&source_name);
            outcome.entry
          })
          .map_err(store_save_error)
      })
      .await
      .map_err(|source| {
        ApiError::internal(
          Error::TaskFailed {
            task: "vault save",
            source,
          }
          .web_message(),
        )
      })?
    })
  }

  fn set_visibility(
    &self,
    _principal: &Principal,
    id: EntryId,
    to: Visibility,
    revision: Revision,
  ) -> VaultFuture<'_, StdResult<Entry, ApiError>> {
    if let Some(error) = &self.vault_error {
      return Box::pin(std::future::ready(Err(ApiError::internal(error.to_string()))));
    }
    let locations = self.entry_locations();
    let path = id.into_string();
    Box::pin(async move {
      tokio::task::spawn_blocking(move || {
        for (name, location) in &locations {
          match read_entry(location, &path) {
            Ok(_) => {
              let mut entry = set_entry_visibility(location, &path, to, revision.as_str()).map_err(store_save_error)?;
              entry.source.clone_from(name);
              return Ok(entry);
            }
            Err(WorkingError::EntryNotFound) => {}
            Err(other) => return Err(store_error(other)),
          }
        }
        Err(store_error(WorkingError::EntryNotFound))
      })
      .await
      .map_err(|source| {
        ApiError::internal(
          Error::TaskFailed {
            task: "vault visibility",
            source,
          }
          .web_message(),
        )
      })?
    })
  }

  fn delete(&self, _principal: &Principal, id: EntryId) -> VaultFuture<'_, StdResult<(), ApiError>> {
    if let Some(error) = &self.vault_error {
      return Box::pin(std::future::ready(Err(ApiError::internal(error.to_string()))));
    }
    let locations = self.entry_locations();
    let path = id.into_string();
    Box::pin(async move {
      tokio::task::spawn_blocking(move || {
        for (_, location) in &locations {
          match read_entry(location, &path) {
            Ok(_) => return delete_entry(location, &path).map_err(store_error),
            Err(WorkingError::EntryNotFound) => {}
            Err(other) => return Err(store_error(other)),
          }
        }
        Err(store_error(WorkingError::EntryNotFound))
      })
      .await
      .map_err(|source| {
        ApiError::internal(
          Error::TaskFailed {
            task: "vault delete",
            source,
          }
          .web_message(),
        )
      })?
    })
  }

  fn status(&self) -> VaultFuture<'_, Status> {
    Box::pin(async move {
      let _ = self.schedule_refresh(true);
      let mut status = self.state.lock().map_or_else(
        |_| Status {
          phase: Phase::Failed,
          ready: false,
          last_error: Some("vault status lock poisoned".into()),
          source_commit: None,
        },
        |state| state.status.clone(),
      );
      if status.last_error.is_none() {
        status.last_error.clone_from(&self.sources_error);
      }
      status
    })
  }

  fn refresh(&self, _principal: &Principal) -> VaultFuture<'_, StdResult<(), ApiError>> {
    Box::pin(async move { self.schedule_refresh(false).map_err(ApiError::internal) })
  }
}

/// Seconds a redeemed collaborator session stays valid (§5.2). Bound
/// sessions die sooner when their invite is revoked.
const COLLABORATOR_SESSION_TTL_SECS: u64 = 90 * 24 * 60 * 60;

fn invite_store(config: Option<&Path>) -> StdResult<api::invites::InviteStore, String> {
  configuration::invites_path(config)
    .map(api::invites::InviteStore::at)
    .ok_or_else(|| "set APP_CONFIG or APP_CONFIG_HOME".to_owned())
}

fn collaborator_session_store(config: Option<&Path>) -> StdResult<api::sessions::SessionStore, String> {
  configuration::sessions_path(config)
    .map(api::sessions::SessionStore::at)
    .ok_or_else(|| "set APP_CONFIG or APP_CONFIG_HOME".to_owned())
}

fn token_store(config: Option<&Path>) -> StdResult<api::tokens::TokenStore, String> {
  configuration::tokens_path(config)
    .map(api::tokens::TokenStore::at)
    .ok_or_else(|| "set APP_CONFIG or APP_CONFIG_HOME".to_owned())
}

fn grant_store(config: Option<&Path>) -> StdResult<GrantStore, String> {
  configuration::grants_path(config)
    .map(GrantStore::at)
    .ok_or_else(|| "set APP_CONFIG or APP_CONFIG_HOME".to_owned())
}

fn credential_store(config: Option<&Path>) -> StdResult<api::credentials::CredentialStore, String> {
  configuration::credentials_path(config)
    .map(api::credentials::CredentialStore::at)
    .ok_or_else(|| "set APP_CONFIG or APP_CONFIG_HOME".to_owned())
}

fn grant_summary(record: api::grants::GrantRecord) -> WebGrantSummary {
  let (entry, visibility) = match record.target {
    GrantTarget::Entry(id) => (Some(id), None),
    GrantTarget::Visibility(band) => (None, Some(band)),
  };
  WebGrantSummary {
    id: record.id,
    subject: record.subject,
    entry,
    visibility,
    access: record.access,
    created: record.created,
  }
}

fn invite_summary(record: api::invites::InviteRecord, email: Option<String>) -> WebInviteSummary {
  WebInviteSummary {
    id: record.id,
    label: record.label,
    role: record.role,
    created: record.created,
    expires_at: record.expires,
    redeemed_at: record.redeemed_at,
    session_ids: record.session_ids,
    token_id: record.token_id,
    email,
  }
}

fn collaborator_session(record: api::sessions::SessionRecord) -> WebCollaboratorSession {
  WebCollaboratorSession {
    id: record.id,
    invite_id: record.invite_id,
    role: record.role,
    created: record.created,
    last_used: record.last_used,
  }
}

fn unix_now() -> u64 {
  std::time::SystemTime::now()
    .duration_since(std::time::UNIX_EPOCH)
    .map_or(0, |elapsed| elapsed.as_secs())
}

impl VaultSearch for VaultService {
  fn validate(&self) -> VaultFuture<'_, StdResult<String, String>> {
    Box::pin(async move {
      if let Some(error) = &self.vault_error {
        return Err(error.to_string());
      }
      super::validation::validate(&self.root, &self.vault.dir)
        .await
        .map_err(|error| error.web_message())
    })
  }

  fn connection_command(&self) -> VaultFuture<'_, Option<String>> {
    Box::pin(async move {
      self
        .broker_client
        .as_ref()
        .map(|path| path.to_string_lossy().into_owned())
    })
  }

  fn connection_error(&self) -> VaultFuture<'_, Option<String>> {
    Box::pin(async move { self.broker_error.clone() })
  }

  fn verify_connection(&self) -> VaultFuture<'_, StdResult<String, String>> {
    Box::pin(async move {
      let client = self.broker_client.clone().ok_or_else(|| {
        self
          .broker_error
          .clone()
          .unwrap_or_else(|| "The app-managed MCP launcher is not available.".into())
      })?;
      // §4.2: the socket is no longer owner-equivalent, so the app's own
      // check presents the same credential an installed client receives.
      let token = connection_verification_token(self.config.as_deref())?;
      tokio::task::spawn_blocking(move || verify_client(&client, token.as_deref()))
        .await
        .map_err(|source| {
          Error::TaskFailed {
            task: "vault connection verification",
            source,
          }
          .web_message()
        })?
    })
  }

  fn connect_clients(&self) -> VaultFuture<'_, Vec<ConnectClientStatus>> {
    Box::pin(async move {
      let root = self.root.clone();
      let launcher = self.broker_client.clone();
      let state_dir = self.state_dir.clone();
      #[cfg(target_os = "linux")]
      let openbot_client = self
        .broker
        .as_ref()
        .and_then(|broker| broker.openbot_client())
        .map(Path::to_path_buf);
      #[cfg(not(target_os = "linux"))]
      let openbot_client: Option<PathBuf> = None;
      tokio::task::spawn_blocking(move || {
        let mut statuses = super::connect::client_statuses(&root, launcher.as_deref());
        #[cfg(target_os = "linux")]
        {
          let uid = super::openbot_grant::account_uid();
          let granted = super::openbot_grant::granted_uid(&state_dir);
          let grant_file_present = super::openbot_grant::grant_file_present(&state_dir);
          let (phase, detail) = match (openbot_client.as_ref(), uid) {
            (None, _) if granted.is_some() => (
              ConnectClientPhase::Conflict,
              "The OpenBot listener is unavailable, but an existing grant can be revoked.",
            ),
            (None, _) => (
              ConnectClientPhase::Unavailable,
              "The OpenBot vault listener is unavailable.",
            ),
            (_, Err(_)) if granted.is_some() => (
              ConnectClientPhase::Conflict,
              "The OpenBot account is unavailable, but its existing grant can be revoked.",
            ),
            (_, Err(_)) => (
              ConnectClientPhase::Unavailable,
              "The OpenBot system account is unavailable.",
            ),
            (_, Ok(uid)) if granted == Some(uid) => (
              ConnectClientPhase::Installed,
              "Vault access is granted. Configure and test the server in OpenBot.",
            ),
            (_, Ok(_)) if granted.is_some() => (
              ConnectClientPhase::Conflict,
              "A different account has a grant. Review it before proceeding.",
            ),
            (_, Ok(_)) if grant_file_present => (
              ConnectClientPhase::InvalidConfig,
              "The OpenBot grant cannot be read safely. Inspect the vault state directory before proceeding.",
            ),
            _ => (
              ConnectClientPhase::Ready,
              "Ready to grant the OpenBot system account read-only vault access.",
            ),
          };
          statuses.push(ConnectClientStatus {
            client: ConnectClient::OpenBot,
            phase,
            entry_name: None,
            removable: matches!(phase, ConnectClientPhase::Installed | ConnectClientPhase::Conflict),
            managed: configuration::env_os("OPENBOT_TEAM_ADDRESS").is_some()
              && configuration::env_os("OPENBOT_TEAM_TOKEN_FILE").is_some(),
            detail: detail.into(),
            config_path: openbot_client.map_or_else(String::new, |path| path.display().to_string()),
          });
        }
        #[cfg(not(target_os = "linux"))]
        let _ = (state_dir, openbot_client);
        statuses
      })
      .await
      .unwrap_or_default()
    })
  }

  fn connect_client_action(&self, client: ConnectClient, install: bool) -> VaultFuture<'_, StdResult<String, String>> {
    Box::pin(async move {
      #[cfg(target_os = "linux")]
      if client == ConnectClient::OpenBot {
        let state_dir = self.state_dir.clone();
        let launcher = self
          .broker
          .as_ref()
          .and_then(|broker| broker.openbot_client())
          .map(Path::to_path_buf);
        return tokio::task::spawn_blocking(move || {
          if install {
            let launcher = launcher
              .as_deref()
              .ok_or("The OpenBot vault listener is unavailable.")?;
            let uid = super::openbot_grant::account_uid().map_err(|error| error.web_message())?;
            if super::openbot_grant::granted_uid(&state_dir) != Some(uid) {
              super::openbot_grant::grant(&state_dir, uid).map_err(|error| error.web_message())?;
            }
            if configuration::env_os("OPENBOT_TEAM_ADDRESS").is_some() {
              super::openbot_management::change(launcher, true)
                .map(|message| format!("OpenBot account access granted. {message}"))
                .map_err(|source| Error::OpenbotManagementSetupFailed {
                  source: Box::new(source),
                })
                .map_err(|error| error.web_message())
            } else {
              Ok("OpenBot account access granted. Configure and verify the connection in OpenBot.".into())
            }
          } else {
            super::openbot_grant::revoke(&state_dir).map_err(|error| error.web_message())?;
            if configuration::env_os("OPENBOT_TEAM_ADDRESS").is_some() {
              let launcher = launcher
                .as_deref()
                .ok_or("OpenBot access was revoked, but the server could not be identified for removal.")?;
              super::openbot_management::change(launcher, false)
                .map(|message| format!("OpenBot account access revoked. {message}"))
                .map_err(|source| Error::OpenbotManagementRemovalFailed {
                  source: Box::new(source),
                })
                .map_err(|error| error.web_message())
            } else {
              Ok("OpenBot account access revoked.".into())
            }
          }
        })
        .await
        .map_err(|source| {
          Error::TaskFailed {
            task: "OpenBot grant",
            source,
          }
          .web_message()
        })?;
      }
      let root = self.root.clone();
      let launcher = self.broker_client.clone();
      tokio::task::spawn_blocking(move || {
        super::connect::client_action(
          &root,
          launcher.as_deref(),
          client,
          install,
          super::connect::InstallCredential::None,
        )
      })
      .await
      .map_err(|source| {
        Error::TaskFailed {
          task: "client configuration",
          source,
        }
        .web_message()
      })?
    })
  }

  fn local_service_status(&self) -> VaultFuture<'_, LocalServiceStatus> {
    Box::pin(async move {
      let root = self.root.clone();
      tokio::task::spawn_blocking(move || super::connect::service_status(&root))
        .await
        .unwrap_or_else(|_| LocalServiceStatus {
          phase: LocalServicePhase::Unsupported,
          enabled: false,
          active: false,
          detail: "Could not inspect desktop autostart.".into(),
        })
    })
  }

  fn invite_create(
    &self,
    label: Option<String>,
    role: Role,
    expires_at: Option<u64>,
  ) -> VaultFuture<'_, StdResult<WebCreatedInvite, String>> {
    Box::pin(async move {
      let minted = invite_store(self.config.as_deref())?
        .create(label, role, expires_at)
        .map_err(|error| error.to_string())?;
      Ok(WebCreatedInvite {
        id: minted.id,
        opaque: minted.opaque,
        role,
        expires_at,
      })
    })
  }

  fn invite_preview(&self, opaque: &str) -> VaultFuture<'_, Option<WebInviteSummary>> {
    let opaque = opaque.to_owned();
    Box::pin(async move {
      let record = invite_store(self.config.as_deref()).ok()?.preview(&opaque)?;
      let email = credential_store(self.config.as_deref())
        .ok()
        .and_then(|store| store.email_for_invite(&record.id));
      Some(invite_summary(record, email))
    })
  }

  fn invite_redeem(
    &self,
    opaque: &str,
    email: Option<String>,
    password: Option<String>,
  ) -> VaultFuture<'_, StdResult<WebRedeemedInvite, String>> {
    let opaque = opaque.to_owned();
    Box::pin(async move {
      // §6: credentials are validated — shape, strength, and email
      // availability — before the single-use link is burned, so a
      // typo never costs the collaborator their invite.
      let credentials = match (email, password) {
        (Some(email), Some(password)) => {
          api::credentials::normalize_email(&email)
            .ok_or_else(|| api::credentials::CredentialError::InvalidEmail.to_string())?;
          api::credentials::validate_password(&password).map_err(|error| error.to_string())?;
          let store = credential_store(self.config.as_deref())?;
          if !store.email_available(&email) {
            return Err(api::credentials::CredentialError::EmailTaken.to_string());
          }
          Some((store, email, password))
        }
        (None, None) => None,
        _ => return Err("Email and password must be set together.".to_owned()),
      };
      let invites = invite_store(self.config.as_deref())?;
      let Some(record) = invites.redeem(&opaque) else {
        return Err("This invite link is invalid or has expired.".to_owned());
      };
      let registered_email = match credentials {
        Some((store, email, password)) => {
          let credential = store
            .set(&record.id, &email, &password)
            .map_err(|error| error.to_string())?;
          Some(credential.email)
        }
        None => None,
      };
      let expires = unix_now().saturating_add(COLLABORATOR_SESSION_TTL_SECS);
      let session = collaborator_session_store(self.config.as_deref())?
        .create(&record.id, record.role, expires)
        .map_err(|error| error.to_string())?;
      invites
        .bind_session(&record.id, &session.id)
        .map_err(|error| error.to_string())?;
      let token_name = record
        .label
        .clone()
        .filter(|label| !label.trim().is_empty())
        .unwrap_or_else(|| format!("invite-{}", record.id));
      let token = token_store(self.config.as_deref())?
        .mint_for_invite(&token_name, record.role.scopes(), &record.id)
        .map_err(|error| error.to_string())?;
      invites
        .bind_token(&record.id, &token.id)
        .map_err(|error| error.to_string())?;
      Ok(WebRedeemedInvite {
        session_cookie: session.cookie_value,
        token_opaque: token.opaque,
        role: record.role,
        label: record.label,
        email: registered_email,
      })
    })
  }

  fn collaborator_sign_in(
    &self,
    email: String,
    password: String,
  ) -> VaultFuture<'_, StdResult<WebSignedInInvite, String>> {
    Box::pin(async move {
      // §6: one indistinguishable refusal for an unknown email, a
      // wrong password, and a revoked invite alike.
      let denied = || "Email or password is incorrect.".to_owned();
      let normalized = api::credentials::normalize_email(&email);
      let invite_id = credential_store(self.config.as_deref())?
        .verify(&email, &password)
        .ok_or_else(denied)?;
      let invites = invite_store(self.config.as_deref())?;
      let record = invites
        .find(&invite_id)
        .map_err(|error| error.to_string())?
        .ok_or_else(denied)?;
      let expires = unix_now().saturating_add(COLLABORATOR_SESSION_TTL_SECS);
      let session = collaborator_session_store(self.config.as_deref())?
        .create(&record.id, record.role, expires)
        .map_err(|error| error.to_string())?;
      invites
        .bind_session(&record.id, &session.id)
        .map_err(|error| error.to_string())?;
      Ok(WebSignedInInvite {
        session_cookie: session.cookie_value,
        email: normalized.unwrap_or(email),
        role: record.role,
        label: record.label,
      })
    })
  }

  fn invites(&self) -> VaultFuture<'_, Vec<WebInviteSummary>> {
    Box::pin(async move {
      let Ok(store) = invite_store(self.config.as_deref()) else {
        return Vec::new();
      };
      let Ok(records) = store.list() else {
        return Vec::new();
      };
      let credentials = credential_store(self.config.as_deref()).ok();
      records
        .into_iter()
        .map(|record| {
          let email = credentials
            .as_ref()
            .and_then(|store| store.email_for_invite(&record.id));
          invite_summary(record, email)
        })
        .collect()
    })
  }

  fn invite_revoke(&self, id: &str) -> VaultFuture<'_, StdResult<bool, String>> {
    let id = id.to_owned();
    Box::pin(async move {
      let Some(record) = invite_store(self.config.as_deref())?
        .revoke(&id)
        .map_err(|error| error.to_string())?
      else {
        return Ok(false);
      };
      collaborator_session_store(self.config.as_deref())?
        .revoke_by_invite(&record.id)
        .map_err(|error| error.to_string())?;
      grant_store(self.config.as_deref())?
        .revoke_by_subject(&record.id)
        .map_err(|error| error.to_string())?;
      credential_store(self.config.as_deref())?
        .revoke_by_invite(&record.id)
        .map_err(|error| error.to_string())?;
      if let Some(token_id) = &record.token_id {
        token_store(self.config.as_deref())?
          .revoke(token_id)
          .map_err(|error| error.to_string())?;
      }
      Ok(true)
    })
  }

  fn collaborator_sessions(&self) -> VaultFuture<'_, Vec<WebCollaboratorSession>> {
    Box::pin(async move {
      collaborator_session_store(self.config.as_deref())
        .ok()
        .and_then(|store| store.list().ok())
        .map_or_else(Vec::new, |records| {
          records.into_iter().map(collaborator_session).collect()
        })
    })
  }

  fn revoke_collaborator_session(&self, id: &str) -> VaultFuture<'_, StdResult<bool, String>> {
    let id = id.to_owned();
    Box::pin(async move {
      collaborator_session_store(self.config.as_deref())?
        .revoke(&id)
        .map_err(|error| error.to_string())
    })
  }
  fn grant_create(
    &self,
    subject: String,
    target: GrantTarget,
    access: Access,
  ) -> VaultFuture<'_, StdResult<WebGrantSummary, String>> {
    Box::pin(async move {
      if subject.trim().is_empty() {
        return Err("Choose an invite to share with.".to_owned());
      }
      let record = grant_store(self.config.as_deref())?
        .grant(&subject, target, access)
        .map_err(|error| error.to_string())?;
      Ok(grant_summary(record))
    })
  }

  fn grants(&self) -> VaultFuture<'_, Vec<WebGrantSummary>> {
    Box::pin(async move {
      grant_store(self.config.as_deref())
        .ok()
        .and_then(|store| store.list().ok())
        .map_or_else(Vec::new, |records| records.into_iter().map(grant_summary).collect())
    })
  }

  fn grant_revoke(&self, id: &str) -> VaultFuture<'_, StdResult<bool, String>> {
    let id = id.to_owned();
    Box::pin(async move {
      grant_store(self.config.as_deref())?
        .revoke(&id)
        .map_err(|error| error.to_string())
    })
  }
  fn local_service_action(&self, enable: bool) -> VaultFuture<'_, StdResult<String, String>> {
    Box::pin(async move {
      let root = self.root.clone();
      tokio::task::spawn_blocking(move || super::connect::service_action(&root, enable))
        .await
        .map_err(|source| {
          Error::TaskFailed {
            task: "desktop autostart",
            source,
          }
          .web_message()
        })?
    })
  }
}

struct PendingLauncherPointer(PathBuf);

impl PendingLauncherPointer {
  fn publish(self, pointer: &Path) -> Result<()> {
    fs::rename(&self.0, pointer).map_err(|source| Error::VaultLauncherPointerIo {
      operation: "could not activate the prepared vault snapshot",
      path: pointer.to_path_buf(),
      source,
    })
  }
}

impl Drop for PendingLauncherPointer {
  fn drop(&mut self) {
    let _ = fs::remove_file(&self.0);
  }
}

fn prepare_launcher_pointer(state_dir: &Path, launcher: &Path) -> Result<PendingLauncherPointer> {
  let temporary_pointer = state_dir.join("current-launcher.tmp");
  if let Ok(metadata) = fs::symlink_metadata(&temporary_pointer) {
    if metadata.file_type().is_symlink() {
      return Err(Error::VaultLauncherPointerSymlink);
    }
    fs::remove_file(&temporary_pointer).map_err(|source| Error::VaultLauncherPointerIo {
      operation: "could not remove the stale temporary launcher pointer",
      path: temporary_pointer.clone(),
      source,
    })?;
  }
  let mut pointer_file = OpenOptions::new()
    .write(true)
    .create_new(true)
    .mode(0o600)
    .open(&temporary_pointer)
    .map_err(|source| Error::VaultLauncherPointerIo {
      operation: "could not create the temporary launcher pointer",
      path: temporary_pointer.clone(),
      source,
    })?;
  let pending_pointer = PendingLauncherPointer(temporary_pointer.clone());
  pointer_file
    .write_all(launcher.as_os_str().as_encoded_bytes())
    .map_err(|source| Error::VaultLauncherPointerIo {
      operation: "could not persist the active vault launcher",
      path: temporary_pointer,
      source,
    })?;
  drop(pointer_file);
  Ok(pending_pointer)
}

fn start_broker(
  root: &Path,
  state_dir: &Path,
  enabled: bool,
  config: Option<&Path>,
  session: Arc<Mutex<SessionSlot>>,
) -> (Option<Arc<Broker>>, Option<PathBuf>, Option<String>) {
  if !enabled {
    return (None, None, None);
  }
  // §4.2: the owner socket authenticates every request against the same
  // token store the HTTP API uses, so local and remote tools share one gate.
  let tokens = configuration::tokens_path(config).map(api::tokens::TokenStore::at);
  // §8: the same configuration enables agent credentials on the socket.
  // An agent secret authenticates in place of a token, but the request
  // is then bound to that agent's proposal-only surface — never reads.
  let agents = configuration::agents_path(config).map(api::agents::AgentStore::at);
  let proposals = agents
    .as_ref()
    .map(|_| ProposalService::new(root.to_path_buf(), config.map(Path::to_path_buf)));
  match Broker::start(state_dir, root, session, tokens, agents, proposals) {
    Ok((broker, client)) => (Some(Arc::new(broker)), Some(client), None),
    Err(error) => {
      eprintln!("Could not start the read-only vault connection broker: {error}");
      (None, None, Some(error))
    }
  }
}

/// §4.1 default grant an installed tool receives; the connection check
/// presents the same grant so it exercises the path a client will take.
const VERIFY_SCOPES: &str = "read:public,read:internal,write:internal";

/// Store name for the connection check — minting revokes the same name
/// first, so repeated checks never accumulate tokens.
const VERIFY_TOKEN_NAME: &str = "connect-verify";

/// The credential `verify_client` presents (§4.2). `None` only when no
/// token store is configured — and then the broker has no store either,
/// so its gate is off and no credential is needed.
fn connection_verification_token(config: Option<&Path>) -> StdResult<Option<String>, String> {
  connection_verification_token_at(configuration::tokens_path(config).as_deref())
}

fn connection_verification_token_at(path: Option<&Path>) -> StdResult<Option<String>, String> {
  let Some(path) = path else {
    return Ok(None);
  };
  let scopes = VERIFY_SCOPES
    .parse::<api::Scopes>()
    .map_err(|error| error.to_string())?;
  let minted = super::connect::mint_connection_token(Some(path), VERIFY_TOKEN_NAME, scopes)?;
  Ok(Some(minted.opaque))
}

pub(super) fn verify_client(client: &Path, token: Option<&str>) -> StdResult<String, String> {
  let mut command = Command::new(client);
  command.env(configuration::env_key("MCP_CONNECT_TIMEOUT"), "5");
  if let Some(opaque) = token {
    command.env(configuration::env_key("TOKEN"), opaque);
  }
  let mut process = command
    .stdin(Stdio::piped())
    .stdout(Stdio::piped())
    .stderr(Stdio::null())
    .spawn()
    .map_err(|source| Error::VaultMcpSpawn { source }.web_message())?;
  let mut stdin = process
    .stdin
    .take()
    .ok_or_else(|| Error::VaultMcpStdinUnavailable.web_message())?;
  let stdout = process
    .stdout
    .take()
    .ok_or_else(|| Error::VaultMcpStdoutUnavailable.web_message())?;
  let mut stdout = BufReader::new(stdout);
  let outcome = (|| {
    let initialize = broker_exchange(
      &mut stdin,
      &mut stdout,
      &json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"connect-check","version":"0.1.0"}}}),
    )
    .map_err(|error| error.web_message())?;
    if initialize
      .pointer("/result/protocolVersion")
      .and_then(Value::as_str)
      .is_none()
    {
      return Err(Error::VaultMcpInitializationIncomplete.web_message());
    }
    stdin
      .write_all(b"{\"jsonrpc\":\"2.0\",\"method\":\"notifications/initialized\"}\n")
      .and_then(|()| stdin.flush())
      .map_err(|source| Error::VaultMcpInitialize { source }.web_message())?;
    let tools = broker_exchange(
      &mut stdin,
      &mut stdout,
      &json!({"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}),
    )
    .map_err(|error| error.web_message())?;
    validate_broker_tool_list(&tools)?;
    let search = broker_exchange(
      &mut stdin,
      &mut stdout,
      &json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"bm_search","arguments":{"query":"source of truth","page":1,"page_size":1,"mode":"text","output_format":"json","project":"sot-fixtures"}}}),
    )
    .map_err(|error| error.web_message())?;
    if search.pointer("/result/isError").and_then(Value::as_bool) == Some(true) {
      return Err(Error::VaultMcpSearchProbeFailed.web_message());
    }
    if let Some(entry) = parse_search_results(&search["result"], 1)
      .map_err(|error| error.web_message())?
      .into_iter()
      .next()
    {
      let read = broker_exchange(
        &mut stdin,
        &mut stdout,
        &json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"bm_read","arguments":{"identifier":entry.id.into_string(),"project":"sot-fixtures"}}}),
      )
      .map_err(|error| error.web_message())?;
      if read.pointer("/result/isError").and_then(Value::as_bool) == Some(true) {
        return Err(Error::VaultMcpReadProbeFailed.web_message());
      }
      Ok("Verified app connection: search and read both worked through the read-only mirror.".to_owned())
    } else {
      Ok("Verified app connection and search. No matching indexed entries were available to test a read.".to_owned())
    }
  })();
  let _ = process.kill();
  let _ = process.wait();
  outcome
}

fn broker_exchange(
  stdin: &mut ProcessChildStdin,
  stdout: &mut BufReader<ProcessChildStdout>,
  request: &Value,
) -> Result<Value> {
  let mut line = serde_json::to_vec(&request).map_err(|source| Error::VaultMcpEncode { source })?;
  line.push(b'\n');
  stdin
    .write_all(&line)
    .and_then(|()| stdin.flush())
    .map_err(|source| Error::VaultMcpWrite { source })?;
  let mut response = String::new();
  stdout
    .read_line(&mut response)
    .map_err(|source| Error::VaultMcpRead { source })?;
  if response.is_empty() {
    return Err(Error::VaultMcpClosed);
  }
  let response: Value = serde_json::from_str(&response).map_err(|source| Error::VaultMcpInvalidJson { source })?;
  if response.get("error").is_some() {
    return Err(Error::VaultMcpRequestFailed {
      detail: response
        .pointer("/error/message")
        .and_then(Value::as_str)
        .unwrap_or("MCP request failed")
        .to_owned(),
    });
  }
  Ok(response)
}

async fn connect_snapshot(launcher: PathBuf) -> StdResult<McpSession, String> {
  tokio::task::spawn_blocking(move || {
    let session = McpSession::connect(&launcher).map_err(|error| error.web_message())?;
    session.probe().map_err(|error| error.web_message())?;
    Ok(session)
  })
  .await
  .map_err(|source| {
    Error::TaskFailed {
      task: "vault readiness check",
      source,
    }
    .web_message()
  })?
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn verification_tokens_are_minted_only_when_a_store_exists_and_are_recycled() {
    assert_eq!(
      connection_verification_token_at(None).expect("no store is not an error"),
      None,
      "without a store the broker gate is off, so no credential is needed"
    );
    let base = temp_dir().join(format!("verify token {}", id()));
    fs::create_dir_all(&base).expect("create verify token fixture");
    let store = base.join("tokens.json");
    let first = connection_verification_token_at(Some(&store))
      .expect("mint")
      .expect("token");
    assert!(first.starts_with("v1."), "opaque shape: {first}");
    connection_verification_token_at(Some(&store)).expect("second mint");
    let records = api::tokens::TokenStore::at(store).list().expect("list minted tokens");
    assert_eq!(
      records.len(),
      1,
      "the check recycles its store name instead of accumulating tokens: {records:?}"
    );
    fs::remove_dir_all(base).expect("remove verify token fixture");
  }

  #[tokio::test]
  async fn failed_vault_selection_never_reads_or_changes_the_sample() {
    let root = temp_dir().join(format!(
      "unresolved-vault-{}-{}",
      id(),
      SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock is after epoch")
        .as_nanos()
    ));
    let sample = root.join("notes/public/memory");
    fs::create_dir_all(&sample).expect("create sample fixture");
    let entry = sample.join("example.md");
    fs::write(&entry, "original").expect("write sample fixture");

    let service = VaultService::with_config(root.clone(), Some(&root.join("missing-config.toml")));
    let path = "public/memory/example.md".to_owned();
    let owner = Principal::owner();
    assert!(service.validate().await.is_err());
    assert!(service.search(&owner, Query::new("original", 10)).await.is_err());
    assert!(service.read(&owner, EntryId::new(&path)).await.is_err());
    assert!(
      service
        .save(
          &owner,
          Draft {
            id: EntryId::new(&path),
            title: String::new(),
            body: "changed".into(),
            revision: Some(Revision::new("revision")),
            base: None,
            visibility: Visibility::Private,
            source: None,
          },
        )
        .await
        .is_err()
    );
    assert_eq!(fs::read_to_string(entry).expect("read sample fixture"), "original");
    drop(service);
    fs::remove_dir_all(root).expect("remove sample fixture");
  }

  #[test]
  fn state_boundary_keeps_working_vault_separate() {
    let root = Path::new("/tmp/boundary-repository");
    let vault = VaultLocation::fallback(root);
    assert!(validate_state_path(&root.join(".local/state/sot/vault"), root, &vault).is_ok());
    assert!(validate_state_path(&root.join("notes/state"), root, &vault).is_err());
    assert!(validate_state_path(&root.join("other"), root, &vault).is_ok());
    assert!(validate_state_path(&root.join(".git/state"), root, &vault).is_err());
    assert!(validate_state_path(root, root, &vault).is_err());
    assert!(validate_state_path(Path::new("/tmp/boundary-state"), root, &vault).is_ok());
  }

  #[test]
  fn snapshot_install_publishes_pointer_and_session_together() {
    let state_dir = temp_service_state_dir();
    let current = synthetic_prepared(&state_dir, "current", 'a', "generation-a");
    let next = synthetic_prepared(&state_dir, "next", 'b', "generation-b");
    let current_launcher = current.launcher.clone();
    let current_commit = current.commit.clone();
    let next_launcher = next.launcher.clone();
    let next_commit = next.commit.clone();
    fs::write(
      state_dir.join("current-launcher"),
      current_launcher.as_os_str().as_encoded_bytes(),
    )
    .expect("write current launcher pointer");
    let service = service_with_active_snapshot(&state_dir, current);

    let active = service.session.lock().expect("hold the active session");
    let installing_service = service.clone();
    let installer = thread::spawn(move || installing_service.install_snapshot(next, false));
    let staging_deadline = Instant::now() + Duration::from_secs(5);
    while !state_dir.join("current-launcher.tmp").exists() && Instant::now() < staging_deadline {
      thread::sleep(Duration::from_millis(1));
    }
    let pointer_staged_while_session_is_held = state_dir.join("current-launcher.tmp").exists();
    let pointer_while_session_is_held =
      fs::read_to_string(state_dir.join("current-launcher")).expect("read pointer while install waits on the session");
    drop(active);
    installer
      .join()
      .expect("snapshot install thread completes")
      .expect("publish the prepared generation");

    assert!(
      pointer_staged_while_session_is_held,
      "temp pointer is staged before publication waits"
    );
    assert!(!state_dir.join("current-launcher.tmp").exists());
    assert_eq!(pointer_while_session_is_held, current_launcher.to_string_lossy());
    assert_eq!(
      fs::read_to_string(state_dir.join("current-launcher")).expect("read active launcher pointer"),
      next_launcher.to_string_lossy()
    );
    let state = service.state.lock().expect("lock vault state");
    assert_eq!(state.launcher.as_ref(), Some(&next_launcher));
    assert_eq!(state.status.source_commit.as_deref(), Some(next_commit.as_str()));
    drop(state);
    let active = service.session.lock().expect("lock active session");
    assert_eq!(
      active.identity,
      Some(SessionIdentity::new(&next_launcher, &next_commit)),
      "published session identity matches the committed launcher and snapshot"
    );
    let response = active
      .session
      .as_ref()
      .expect("active session is installed")
      .call_tool("bm_search", &json!({"query":"synthetic"}))
      .expect("call the active synthetic session");
    assert_eq!(
      response.pointer("/content/0/text").and_then(Value::as_str),
      Some("generation-b")
    );
    drop(active);
    drop(service);
    fs::remove_dir_all(state_dir).expect("remove isolated refresh fixture");
    assert_ne!(current_commit, next_commit);
  }

  #[test]
  fn failed_pointer_staging_preserves_the_current_generation_binding() {
    let state_dir = temp_service_state_dir();
    let current = synthetic_prepared(&state_dir, "current", 'a', "generation-a");
    let next = synthetic_prepared(&state_dir, "next", 'b', "generation-b");
    let current_launcher = current.launcher.clone();
    let current_commit = current.commit.clone();
    fs::write(
      state_dir.join("current-launcher"),
      current_launcher.as_os_str().as_encoded_bytes(),
    )
    .expect("write current launcher pointer");
    std::os::unix::fs::symlink("unowned-target", state_dir.join("current-launcher.tmp"))
      .expect("create rejected staging path");
    let service = service_with_active_snapshot(&state_dir, current);

    let error = match service.install_snapshot(next, false) {
      Ok(()) => panic!("symlinked temporary pointer should be rejected"),
      Err(error) => error,
    };

    assert!(matches!(error, Error::VaultLauncherPointerSymlink));
    assert_eq!(
      fs::read_to_string(state_dir.join("current-launcher")).expect("read current pointer"),
      current_launcher.to_string_lossy()
    );
    let state = service.state.lock().expect("lock vault state");
    assert_eq!(state.launcher.as_ref(), Some(&current_launcher));
    assert_eq!(state.status.source_commit.as_deref(), Some(current_commit.as_str()));
    drop(state);
    let active = service.session.lock().expect("lock active session");
    assert_eq!(
      active.identity,
      Some(SessionIdentity::new(&current_launcher, &current_commit)),
      "failed staging retains the current session identity"
    );
    let response = active
      .session
      .as_ref()
      .expect("current session remains installed")
      .call_tool("bm_search", &json!({"query":"synthetic"}))
      .expect("call the current synthetic session");
    assert_eq!(
      response.pointer("/content/0/text").and_then(Value::as_str),
      Some("generation-a")
    );
    drop(active);
    drop(service);
    fs::remove_dir_all(state_dir).expect("remove isolated refresh fixture");
  }

  #[test]
  fn failed_pointer_rename_preserves_the_current_session_and_state() {
    let state_dir = temp_service_state_dir();
    let current = synthetic_prepared(&state_dir, "current", 'a', "generation-a");
    let next = synthetic_prepared(&state_dir, "next", 'b', "generation-b");
    let current_launcher = current.launcher.clone();
    let current_commit = current.commit.clone();
    fs::create_dir(state_dir.join("current-launcher")).expect("make pointer publication fail");
    let service = service_with_active_snapshot(&state_dir, current);

    let error = match service.install_snapshot(next, false) {
      Ok(()) => panic!("renaming over a directory pointer should fail"),
      Err(error) => error,
    };

    assert!(matches!(error, Error::VaultLauncherPointerIo { .. }));
    assert!(state_dir.join("current-launcher").is_dir());
    assert!(!state_dir.join("current-launcher.tmp").exists());
    let state = service.state.lock().expect("lock vault state");
    assert_eq!(state.launcher.as_ref(), Some(&current_launcher));
    assert_eq!(state.status.source_commit.as_deref(), Some(current_commit.as_str()));
    drop(state);
    let active = service.session.lock().expect("lock active session");
    assert_eq!(
      active.identity,
      Some(SessionIdentity::new(&current_launcher, &current_commit)),
      "failed publication retains the current session identity"
    );
    let response = active
      .session
      .as_ref()
      .expect("current session remains installed")
      .call_tool("bm_search", &json!({"query":"synthetic"}))
      .expect("call the current synthetic session");
    assert_eq!(
      response.pointer("/content/0/text").and_then(Value::as_str),
      Some("generation-a")
    );
    drop(active);
    drop(service);
    fs::remove_dir_all(state_dir).expect("remove isolated refresh fixture");
  }

  #[test]
  fn local_search_does_not_bind_an_existing_session_without_identity() {
    let state_dir = temp_service_state_dir();
    let active = synthetic_prepared(&state_dir, "current", 'a', "generation-a");
    let service = service_with_active_snapshot(&state_dir, active);
    service.session.lock().expect("lock active session").identity = None;

    assert!(service.search_index("synthetic", 10).is_none());
    let active = service.session.lock().expect("lock active session");
    assert!(active.identity.is_none(), "unbound existing session stays unbound");
    assert!(
      active.session.is_some(),
      "rejected session is not replaced or retargeted"
    );
    drop(active);
    drop(service);
    fs::remove_dir_all(state_dir).expect("remove isolated refresh fixture");
  }

  fn service_with_active_snapshot(state_dir: &Path, active: Prepared) -> VaultService {
    let root = temp_dir().join("synthetic-vault");
    let launcher = active.launcher.clone();
    let commit = active.commit.clone();
    VaultService {
      config: None,
      state: Arc::new(Mutex::new(State {
        status: Status {
          phase: Phase::Ready,
          ready: true,
          last_error: None,
          source_commit: Some(commit.clone()),
        },
        launcher: Some(launcher.clone()),
        launcher_validated: true,
        work: RefreshWork::Idle,
        initial_started: true,
        recent_search: None,
      })),
      vault: VaultLocation::fallback(&root),
      sources: Vec::new(),
      sources_error: None,
      vault_error: None,
      root,
      state_dir: state_dir.to_path_buf(),
      helper: PathBuf::new(),
      basic_memory: OsString::new(),
      model_cache_seed: None,
      startup_error: None,
      broker_error: None,
      session: Arc::new(Mutex::new(SessionSlot::bound(&launcher, &commit, Some(active.session)))),
      edit_lock: Arc::new(Mutex::new(())),
      _state_lock: None,
      broker: None,
      broker_client: None,
    }
  }

  fn synthetic_prepared(state_dir: &Path, generation: &str, commit_char: char, marker: &str) -> Prepared {
    let generation_dir = state_dir.join(format!("{}{generation}", configuration::MEMORY_PREFIX));
    fs::create_dir_all(generation_dir.join("source/library")).expect("create synthetic generation");
    let commit = commit_char.to_string().repeat(40);
    fs::write(generation_dir.join("snapshot.commit"), format!("{commit}\n")).expect("write snapshot commit");
    let launcher = generation_dir.join("serve-mcp.sh");
    fs::write(&launcher, "synthetic launcher metadata").expect("write synthetic launcher metadata");
    let marker = serde_json::to_string(marker).expect("encode synthetic marker");
    let source = r#"#!/bin/sh
while IFS= read -r line || [ -n "$line" ]; do
  id=$(printf '%s' "$line" | grep -m 1 -o '"id":[0-9]*' | cut -d: -f2)
  [ -n "$id" ] || continue
  method=$(printf '%s' "$line" | grep -m 1 -o '"method":"[^"]*"' | cut -d'"' -f4)
  case "$method" in
    initialize) result='{"protocolVersion":"2024-11-05"}' ;;
    tools/list) result='{"tools":[{"name":"bm_search"},{"name":"bm_read"}]}' ;;
    tools/call) result="{\"content\":[{\"type\":\"text\",\"text\":__MARKER__}]}" ;;
    *) result='{}' ;;
  esac
  printf '{"jsonrpc":"2.0","id":%s,"result":%s}\n' "$id" "$result"
done
"#
    .replace("__MARKER__", &marker.replace('"', "\\\""));
    let session_command = generation_dir.join("synthetic-session.sh");
    fs::write(&session_command, source).expect("write synthetic MCP session launcher");
    set_permissions(&session_command, Permissions::from_mode(0o700))
      .expect("make synthetic session launcher executable");
    let session = McpSession::connect_test_command(Command::new(&session_command))
      .expect("connect synthetic MCP session through the fixture launcher");
    Prepared {
      launcher,
      commit,
      session,
    }
  }

  fn temp_service_state_dir() -> PathBuf {
    let timestamp = SystemTime::now()
      .duration_since(UNIX_EPOCH)
      .expect("clock is after UNIX epoch")
      .as_nanos();
    let path = temp_dir().join(format!("service-refresh-{}-{timestamp}", id()));
    fs::create_dir(&path).expect("create isolated refresh state");
    set_permissions(&path, Permissions::from_mode(0o700)).expect("secure isolated refresh state");
    path
  }

  #[test]
  fn explicit_refresh_during_preparation_runs_again_after_the_current_attempt() {
    let root = PathBuf::from("/nonexistent-refresh-test");
    let state = State {
      status: Status {
        phase: Phase::SettingUp,
        ready: false,
        last_error: None,
        source_commit: None,
      },
      launcher: None,
      launcher_validated: false,
      work: RefreshWork::Running,
      initial_started: true,
      recent_search: None,
    };
    let service = VaultService {
      config: None,
      state: Arc::new(Mutex::new(state)),
      vault: VaultLocation::fallback(&root),
      sources: Vec::new(),
      sources_error: None,
      vault_error: None,
      root,
      state_dir: PathBuf::new(),
      helper: PathBuf::new(),
      basic_memory: OsString::new(),
      model_cache_seed: None,
      startup_error: None,
      broker_error: None,
      session: Arc::new(Mutex::new(SessionSlot::empty())),
      edit_lock: Arc::new(Mutex::new(())),
      _state_lock: None,
      broker: None,
      broker_client: None,
    };

    service.schedule_refresh(true).expect("status polling is allowed");
    assert!(service.state.lock().unwrap().work == RefreshWork::Running);
    service.schedule_refresh(false).expect("manual refresh is queued");
    service.schedule_refresh(false).expect("multiple requests coalesce");
    assert!(service.finish_refresh(Err("first attempt failed".into())));
    {
      let state = service.state.lock().unwrap();
      assert!(state.work == RefreshWork::Running);
      assert!(state.status.last_error.is_none());
      drop(state);
    }
    assert!(!service.finish_refresh(Err("retry failed".into())));
    let state = service.state.lock().unwrap();
    assert!(state.work == RefreshWork::Idle);
    assert_eq!(state.status.last_error.as_deref(), Some("retry failed"));
  }

  fn write_live_owner_skill(path: &Path, id: &str, title: &str, visibility: &str, description: &str, body: &str) {
    let source = format!(
      "---\nid: {id}\ntype: skill\ntitle: {title}\ncreated: 2026-12-10\nmodified: 2026-12-10\nauthor: manual\nsource_tool: manual\nvisibility: {visibility}\nlifecycle: active\nstatus: active\ndescription: {description}\ntools: []\nagents: []\nsecrets: []\nversion: 1\ntags: []\n---\n\n{body}\n"
    );
    fs::write(path, source).expect("write synthetic owner skill");
  }

  fn write_live_owner_bundle(root: &Path, name: &str, visibility: &str) {
    fs::create_dir_all(root.join("references")).expect("create synthetic bundle references");
    let metadata = json!({
      "id":format!("skill-{name}"),"type":"skill","title":format!("{name} bundle"),
      "created":"2026-12-10","modified":"2026-12-10","author":"manual","source_tool":"manual",
      "visibility":visibility,"lifecycle":"active","tags":[],"version":1,"status":"active",
      "tools":[],"agents":[],"secrets":[]
    });
    let metadata = serde_json::to_string(&metadata).expect("encode synthetic bundle metadata");
    let metadata = serde_json::to_string(&metadata).expect("quote synthetic bundle metadata");
    fs::write(
      root.join("SKILL.md"),
      format!(
        "---\nname: {name}\ndescription: Synthetic {visibility} bundle workflow. Use when asked to verify a synthetic {visibility} bundle delivery.\nmetadata:\n  sot: {metadata}\n---\n\nSynthetic {visibility} bundle body.\n\nTo verify delivery, use the read tool to open `/home/agent/agent/skills/{name}/references/guide.md` and report its marker exactly.\n"
      ),
    )
    .expect("write synthetic bundle skill");
    fs::write(
      root.join("references/guide.md"),
      format!("Synthetic {visibility} bundle sidecar.\n"),
    )
    .expect("write synthetic bundle sidecar");
  }

  fn create_live_owner_fixture(state_dir: &Path) -> (PathBuf, PathBuf, String) {
    let root = state_dir
      .parent()
      .expect("isolated state parent")
      .join(format!("synthetic-project-{}", id()));
    fs::create_dir(&root).expect("create synthetic project root");
    fs::create_dir_all(root.join("build")).expect("create synthetic project");
    fs::create_dir_all(root.join("custom-vault")).expect("create synthetic vault");
    let repository = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
      .join("..")
      .canonicalize()
      .expect("resolve test repository");
    for relative in ["build/agent-mirror.sh", "build/rule-projects.json"] {
      fs::copy(repository.join(relative), root.join(relative)).expect("copy trusted broker resources");
    }
    assert!(
      Command::new("git")
        .args(["init", "--quiet"])
        .current_dir(&root)
        .status()
        .expect("initialize synthetic project")
        .success()
    );
    let root = root.canonicalize().expect("canonicalize synthetic project");
    fs::write(state_dir.join("repository.root"), root.as_os_str().as_encoded_bytes())
      .expect("mark synthetic state owner");
    let config = state_dir.join("vault.toml");
    fs::write(
      &config,
      format!(
        "default = 'synthetic'\n[vaults.synthetic]\npath = '{}/custom-vault'\n",
        root.display()
      ),
    )
    .expect("write synthetic vault config");

    let generation = state_dir.join(format!("{}synthetic", configuration::MEMORY_PREFIX));
    let source_root = generation.join("source/library");
    fs::create_dir_all(source_root.join("internal/skills")).expect("create internal skill fixture");
    fs::create_dir_all(source_root.join("private/skills")).expect("create private skill fixture");
    let commit = "c".repeat(40);
    fs::write(generation.join("snapshot.commit"), format!("{commit}\n")).expect("write snapshot pin");
    let launcher = generation.join("serve-mcp.sh");
    fs::write(&launcher, "synthetic launcher metadata\n").expect("write launcher marker");
    write_live_owner_skill(
      &source_root.join("internal/skills/staff.md"),
      "skill-staff-guide",
      "Staff Guide",
      "internal",
      "Synthetic internal workflow.",
      "Synthetic internal body.",
    );
    write_live_owner_skill(
      &source_root.join("private/skills/account.md"),
      "skill-account-guide",
      "Account Guide",
      "private",
      "Synthetic private workflow.",
      "Synthetic private body.",
    );
    write_live_owner_bundle(
      &source_root.join("internal/skills/staff-bundle"),
      "staff-bundle",
      "internal",
    );
    write_live_owner_bundle(
      &source_root.join("private/skills/account-bundle"),
      "account-bundle",
      "private",
    );
    fs::write(
      state_dir.join("current-launcher"),
      launcher.as_os_str().as_encoded_bytes(),
    )
    .expect("activate synthetic snapshot");
    (root, config, commit)
  }

  fn live_owner_probe_requests(commit: &str) -> Vec<Value> {
    vec![
      json!({"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"synthetic-owner-probe","version":"1"}}}),
      json!({"jsonrpc":"2.0","method":"notifications/initialized"}),
      json!({"jsonrpc":"2.0","id":2,"method":"tools/call","params":{"name":"owner_skills_select","arguments":{"visibility":"internal","id":"skill-staff-guide"}}}),
      json!({"jsonrpc":"2.0","id":3,"method":"tools/call","params":{"name":"bm_read","arguments":{"identifier":"internal/skills/staff.md","exact_source":true,"expected_snapshot_commit":commit}}}),
      json!({"jsonrpc":"2.0","id":4,"method":"tools/call","params":{"name":"owner_skills_select","arguments":{"visibility":"private","id":"skill-account-guide"}}}),
      json!({"jsonrpc":"2.0","id":5,"method":"tools/call","params":{"name":"bm_read","arguments":{"identifier":"private/skills/account.md","exact_source":true,"expected_snapshot_commit":commit}}}),
      json!({"jsonrpc":"2.0","id":6,"method":"tools/call","params":{"name":"owner_skill_bundles_select","arguments":{"visibility":"internal","id":"skill-staff-bundle"}}}),
      json!({"jsonrpc":"2.0","id":7,"method":"tools/call","params":{"name":"owner_skill_bundles_select","arguments":{"visibility":"private","id":"skill-account-bundle"}}}),
    ]
  }

  fn selected_bundle_resource(selection: &Value, suffix: &str) -> String {
    selection
      .pointer("/result/structuredContent/skills/0/resources")
      .and_then(Value::as_array)
      .and_then(|resources| {
        resources.iter().find_map(|resource| {
          let uri = resource.get("uri").and_then(Value::as_str)?;
          uri.ends_with(suffix).then(|| uri.to_owned())
        })
      })
      .expect("selected owner bundle contains requested resource")
  }

  async fn run_live_owner_client(client: PathBuf, requests: Vec<Value>) -> Vec<Value> {
    let mut input = Vec::new();
    for request in requests {
      input.extend(serde_json::to_vec(&request).expect("encode MCP request"));
      input.push(b'\n');
    }
    let output = tokio::task::spawn_blocking(move || {
      let mut process = Command::new("timeout")
        .args(["--signal=TERM", "--kill-after=2s", "20s"])
        .arg(client)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
      process.stdin.take().expect("broker stdin").write_all(&input)?;
      process.wait_with_output()
    })
    .await
    .expect("broker client worker completes")
    .expect("collect MCP responses");
    assert!(
      output.status.success(),
      "broker stderr: {}",
      String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8(output.stdout)
      .expect("broker stdout is UTF-8")
      .lines()
      .map(|line| serde_json::from_str(line).expect("broker response is JSON"))
      .collect()
  }

  fn live_owner_response(responses: &[Value], id: u64) -> &Value {
    responses
      .iter()
      .find(|response| response.get("id") == Some(&json!(id)))
      .expect("response id")
  }

  fn assert_live_standalone_reads(responses: &[Value], commit: &str) {
    for (selection_id, read_id, path, body) in [
      (2, 3, "internal/skills/staff.md", "Synthetic internal body."),
      (4, 5, "private/skills/account.md", "Synthetic private body."),
    ] {
      let selection = live_owner_response(responses, selection_id);
      assert_eq!(
        selection
          .pointer("/result/structuredContent/skills/0/path")
          .and_then(Value::as_str),
        Some(path),
        "owner selector response: {selection}"
      );
      assert_eq!(
        selection
          .pointer("/result/structuredContent/snapshot_commit")
          .and_then(Value::as_str),
        Some(commit)
      );
      let read = live_owner_response(responses, read_id);
      assert_eq!(
        read
          .pointer("/result/structuredContent/snapshot_commit")
          .and_then(Value::as_str),
        Some(commit)
      );
      assert!(
        read
          .pointer("/result/content/0/text")
          .and_then(Value::as_str)
          .is_some_and(|source| source.contains(body))
      );
    }
  }

  fn live_owner_bundle_read_requests(responses: &[Value], commit: &str) -> Vec<Value> {
    let mut requests = vec![json!({
      "jsonrpc":"2.0","id":1,"method":"initialize",
      "params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"synthetic-owner-bundle-probe","version":"1"}}
    })];
    for (selection_id, skill_id) in [(6, "skill-staff-bundle"), (7, "skill-account-bundle")] {
      let selection = live_owner_response(responses, selection_id);
      assert_eq!(
        selection
          .pointer("/result/structuredContent/snapshot_commit")
          .and_then(Value::as_str),
        Some(commit)
      );
      assert_eq!(
        selection
          .pointer("/result/structuredContent/skills/0/id")
          .and_then(Value::as_str),
        Some(skill_id)
      );
      let root_uri = selected_bundle_resource(selection, "/SKILL.md");
      let sidecar_uri = selected_bundle_resource(selection, "/references/guide.md");
      assert!(root_uri.starts_with(&format!("owner-skill://{commit}/")));
      assert!(sidecar_uri.starts_with(&format!("owner-skill://{commit}/")));
      let response_id = 2 + ((selection_id - 6) * 2);
      requests.push(json!({"jsonrpc":"2.0","id":response_id,"method":"resources/read","params":{"uri":root_uri}}));
      requests
        .push(json!({"jsonrpc":"2.0","id":response_id + 1,"method":"resources/read","params":{"uri":sidecar_uri}}));
    }
    requests
  }

  fn assert_live_owner_bundle_reads(responses: &[Value]) {
    for (id, expected) in [
      (2, "Synthetic internal bundle body."),
      (3, "Synthetic internal bundle sidecar."),
      (4, "Synthetic private bundle body."),
      (5, "Synthetic private bundle sidecar."),
    ] {
      assert!(
        live_owner_response(responses, id)
          .pointer("/result/contents/0/text")
          .and_then(Value::as_str)
          .is_some_and(|text| text.contains(expected))
      );
    }
  }

  async fn run_live_owner_cli_materialization(
    cli: &Path,
    launcher: &Path,
    visibility: &str,
    name: &str,
    destination: &Path,
  ) -> std::process::Output {
    let cli = cli.to_path_buf();
    let launcher = launcher.to_path_buf();
    let visibility = visibility.to_owned();
    let name = name.to_owned();
    let destination = destination.to_path_buf();
    tokio::task::spawn_blocking(move || {
      Command::new("timeout")
        .args(["--signal=TERM", "--kill-after=2s", "90s"])
        .arg(cli)
        .args([
          "--materialize-owner-skill",
          &name,
          "--visibility",
          &visibility,
          "--launcher",
        ])
        .arg(launcher)
        .arg("--destination")
        .arg(destination)
        .env_clear()
        .env("PATH", configuration::external_os("PATH").expect("test PATH"))
        .env("LANG", "C.UTF-8")
        .output()
        .expect("run owner materializer CLI against the live synthetic broker")
    })
    .await
    .expect("owner materializer CLI worker completes")
  }

  #[tokio::test]
  #[ignore = "requires an isolated vault state dir and PHASE5_CLI; live owner-broker probe"]
  async fn live_owner_broker_selects_and_reads_synthetic_internal_and_private_skills() {
    let state_dir = PathBuf::from(configuration::env_os("VAULT_STATE_DIR").expect("isolated state directory env"))
      .canonicalize()
      .expect("resolve isolated state directory");
    let cli = PathBuf::from(configuration::env_os("PHASE5_CLI").expect("built CLI binary path env"))
      .canonicalize()
      .expect("resolve CLI binary path");
    assert!(
      configuration::env_os("VAULT_ROOT").is_none(),
      "the live probe must not inherit a vault override"
    );
    assert!(
      fs::read_dir(&state_dir)
        .expect("inspect isolated state directory")
        .next()
        .is_none()
    );
    let (root, config, commit) = create_live_owner_fixture(&state_dir);
    let service = VaultService::with_config(root.clone(), Some(&config));
    let client = PathBuf::from(
      service
        .connection_command()
        .await
        .expect("owner broker launcher is available"),
    );
    let responses = run_live_owner_client(client.clone(), live_owner_probe_requests(&commit)).await;
    assert_live_standalone_reads(&responses, &commit);
    let requests = live_owner_bundle_read_requests(&responses, &commit);
    let bundle_reads = run_live_owner_client(client.clone(), requests).await;
    assert_live_owner_bundle_reads(&bundle_reads);

    let output_root = state_dir.join("materialized-owner-bundles");
    fs::create_dir(&output_root).expect("create synthetic CLI output parent");
    fs::set_permissions(&output_root, Permissions::from_mode(0o700)).expect("secure synthetic CLI output parent");
    let source_root = state_dir.join(format!("{}synthetic/source/library", configuration::MEMORY_PREFIX));
    for (visibility, name) in [("internal", "staff-bundle"), ("private", "account-bundle")] {
      let destination = output_root.join(name);
      let output = run_live_owner_cli_materialization(&cli, &client, visibility, name, &destination).await;
      assert!(
        output.status.success(),
        "CLI failed for {visibility} {name}: {}",
        String::from_utf8_lossy(&output.stderr)
      );
      assert!(
        String::from_utf8_lossy(&output.stderr).contains(&format!("Materialized {visibility} skill {name}")),
        "CLI success output must identify the selected owner skill"
      );
      for relative in ["SKILL.md", "references/guide.md"] {
        assert_eq!(
          fs::read(destination.join(relative)).expect("read materialized owner resource"),
          fs::read(source_root.join(format!("{visibility}/skills/{name}/{relative}")))
            .expect("read synthetic source owner resource"),
          "materialized {visibility} resource {relative} must preserve source bytes"
        );
      }
    }
    drop(service);
    fs::remove_dir_all(root).expect("remove synthetic project");
    fs::remove_dir_all(state_dir).expect("remove isolated owner broker state");
  }
}
