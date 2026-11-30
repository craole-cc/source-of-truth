use {
  super::{
    MAX_QUERY_BYTES,
    MAX_RESULTS,
    mcp::{
      McpSession,
      parse_search_results,
    },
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
    working::{
      edit_entry,
      overlay_paths,
      read_entry,
      save_entry,
      search_paths,
    },
  },
  crate::__internal::prelude::*,
};

#[derive(Clone)]
pub struct VaultService {
  state: Arc<Mutex<State>>,
  root: PathBuf,
  state_dir: PathBuf,
  helper: PathBuf,
  basic_memory: OsString,
  model_cache_seed: Option<PathBuf>,
  startup_error: Option<String>,
  session: Arc<Mutex<Option<McpSession>>>,
  edit_lock: Arc<Mutex<()>>,
  _state_lock: Option<Arc<File>>,
}

struct State {
  status: VaultStatus,
  launcher: Option<PathBuf>,
  launcher_validated: bool,
  work_running: bool,
  initial_started: bool,
  recent_search: Option<IndexedSearch>,
}

struct IndexedSearch {
  query: String,
  limit: usize,
  results: Vec<VaultSearchResult>,
}

struct Prepared {
  launcher: PathBuf,
  commit: String,
  session: McpSession,
}

impl VaultService {
  /// Construct the service without waiting for setup. The first status query
  /// starts preparation, so unrelated pages do not trigger model downloads.
  pub fn new(root: PathBuf) -> Self {
    let configuration = (|| -> StdResult<(PathBuf, PathBuf, PathBuf, Arc<File>), String> {
      let root = root
        .canonicalize()
        .map_err(|error| format!("could not resolve repository root: {error}"))?;
      let mut state_dir = configured_state_dir(&root)?;
      if !state_dir.is_absolute() {
        state_dir = env::current_dir()
          .map_err(|error| format!("could not resolve current directory: {error}"))?
          .join(state_dir);
      }
      if fs::symlink_metadata(&state_dir).is_ok_and(|metadata| metadata.file_type().is_symlink()) {
        return Err("vault state directory must not be a symlink".into());
      }
      let state_dir = canonicalize_candidate(&state_dir)?;
      if state_dir.starts_with(&root) || root.starts_with(&state_dir) {
        return Err("vault state directory must be separate from the repository".into());
      }
      fs::create_dir_all(&state_dir).map_err(|error| format!("could not create vault state directory: {error}"))?;
      if fs::symlink_metadata(&state_dir)
        .map_err(|error| format!("could not inspect vault state directory: {error}"))?
        .file_type()
        .is_symlink()
      {
        return Err("vault state directory must not be a symlink".into());
      }
      let state_dir = state_dir
        .canonicalize()
        .map_err(|error| format!("could not resolve vault state directory: {error}"))?;
      if state_dir.starts_with(&root) || root.starts_with(&state_dir) {
        return Err("vault state directory must be separate from the repository".into());
      }
      check_state_owner(&state_dir, &root)?;
      set_private_permissions(&state_dir)?;
      let state_lock = Arc::new(acquire_state_lock(&state_dir)?);
      let helper =
        env::var_os("SOT_AGENT_MIRROR_SCRIPT").map_or_else(|| root.join(".build/agent-mirror.sh"), PathBuf::from);
      if !helper.is_file() {
        return Err(format!("Basic Memory mirror helper is missing: {}", helper.display()));
      }
      Ok((root, state_dir, helper, state_lock))
    })();
    let (root, state_dir, helper, state_lock, startup_error) = match configuration {
      Ok((root, state_dir, helper, lock)) => (root, state_dir, helper, Some(lock), None),
      Err(error) => (root, PathBuf::new(), PathBuf::new(), None, Some(error)),
    };
    let basic_memory = env::var_os("SOT_BASIC_MEMORY").unwrap_or_else(|| {
      if command_exists("basic-memory") {
        OsString::from("basic-memory")
      } else {
        env::var_os("HOME").map_or_else(
          || OsString::from("basic-memory"),
          |home| PathBuf::from(home).join(".local/bin/basic-memory").into_os_string(),
        )
      }
    });
    let model_cache_seed = env::var_os("SOT_MODEL_CACHE_SEED").map(PathBuf::from);
    let restored = restore_snapshot(&state_dir);
    let initial_status = match restored.as_ref() {
      Some((_, commit)) => VaultStatus {
        phase: VaultPhase::SettingUp,
        ready: false,
        last_error: None,
        source_commit: Some(commit.clone()),
      },
      None => VaultStatus {
        phase: VaultPhase::SettingUp,
        ready: false,
        last_error: None,
        source_commit: None,
      },
    };
    Self {
      state: Arc::new(Mutex::new(State {
        status: if startup_error.is_some() {
          VaultStatus {
            phase: VaultPhase::Failed,
            ready: false,
            last_error: startup_error.clone(),
            source_commit: None,
          }
        } else {
          initial_status
        },
        launcher: restored.map(|(launcher, _)| launcher),
        launcher_validated: false,
        work_running: false,
        initial_started: false,
        recent_search: None,
      })),
      root,
      state_dir,
      helper,
      basic_memory,
      model_cache_seed,
      startup_error,
      session: Arc::new(Mutex::new(None)),
      edit_lock: Arc::new(Mutex::new(())),
      _state_lock: state_lock,
    }
  }

  fn schedule_refresh(&self, initial: bool) -> StdResult<(), String> {
    {
      let mut state = self.state.lock().map_err(|_| "vault status lock poisoned".to_owned())?;
      if let Some(error) = &self.startup_error {
        state.status.phase = VaultPhase::Failed;
        state.status.ready = state.launcher.is_some();
        state.status.last_error = Some(error.clone());
        return Ok(());
      }
      if state.work_running || (initial && state.initial_started) {
        return Ok(());
      }
      state.work_running = true;
      state.initial_started = true;
      state.status.phase = if state.launcher.is_some() {
        VaultPhase::Refreshing
      } else {
        VaultPhase::SettingUp
      };
      state.status.ready = state.launcher_validated;
      state.status.last_error = None;
    }
    let service = self.clone();
    tokio::spawn(async move {
      let outcome = service.prepare_snapshot(initial).await;
      let _ = tokio::task::spawn_blocking(move || service.finish_refresh(outcome)).await;
    });
    Ok(())
  }

  fn finish_refresh(&self, outcome: StdResult<Prepared, String>) {
    let outcome = outcome.and_then(|prepared| self.install_snapshot(prepared, true));
    if let Ok(mut state) = self.state.lock() {
      if let Err(error) = outcome {
        state.status.phase = VaultPhase::Failed;
        state.status.ready = state.launcher_validated;
        state.status.last_error = Some(error);
      }
      state.work_running = false;
    }
  }

  fn install_snapshot(&self, prepared: Prepared, finished: bool) -> StdResult<(), String> {
    let Prepared {
      launcher,
      commit,
      session,
    } = prepared;
    let mut active = self
      .session
      .lock()
      .map_err(|_| "vault session lock poisoned".to_owned())?;
    let mut state = self.state.lock().map_err(|_| "vault status lock poisoned".to_owned())?;
    let retired = active.replace(session);
    state.launcher = Some(launcher.clone());
    state.launcher_validated = true;
    state.status.phase = if finished {
      VaultPhase::Ready
    } else {
      VaultPhase::Refreshing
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

  async fn prepare_snapshot(&self, initial: bool) -> StdResult<Prepared, String> {
    if initial && let Some(snapshot) = self.reuse_current_snapshot().await? {
      return Ok(snapshot);
    }
    let before = generation_directories(&self.state_dir);
    let outcome = async {
      let stdout = self.run_helper().await?;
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
      .map_err(|error| format!("Could not restore the previous index: {error}"))??;
    Ok(None)
  }

  async fn run_helper(&self) -> StdResult<String, String> {
    let mut command = tokio::process::Command::new("sh");
    command
      .arg(&self.helper)
      .arg(&self.state_dir)
      .arg(&self.basic_memory)
      .current_dir(&self.root);
    let reused_seed = self.model_cache_seed.clone().or_else(|| self.previous_model_cache());
    if let Some(seed) = reused_seed.as_ref() {
      command.arg(seed);
    }
    command.kill_on_drop(true);
    let output = match tokio::time::timeout(Duration::from_mins(20), command.output()).await {
      Ok(Ok(output)) => output,
      Ok(Err(error)) => {
        return Err(format!("could not run Basic Memory mirror helper: {error}"));
      }
      Err(_) => return Err("Basic Memory setup exceeded the 20-minute timeout".into()),
    };
    let stdout = String::from_utf8_lossy(&output.stdout);
    if !output.status.success() {
      let stderr = String::from_utf8_lossy(&output.stderr);
      return Err(format!(
        "Basic Memory setup failed: {}",
        concise_error(&stderr, &stdout)
      ));
    }
    Ok(stdout.into_owned())
  }

  async fn activate_snapshot(&self, stdout: &str) -> StdResult<Prepared, String> {
    let launcher = stdout
      .lines()
      .find_map(|line| line.strip_prefix("MCP launcher: "))
      .map(PathBuf::from)
      .ok_or_else(|| "Basic Memory helper did not report its MCP launcher".to_owned())?;
    let commit = snapshot_commit(&self.state_dir, &launcher)
      .ok_or_else(|| "Basic Memory launcher does not belong to a prepared vault snapshot".to_owned())?;
    let session = connect_snapshot(launcher.clone()).await?;
    let pointer = self.state_dir.join("current-launcher");
    let temporary_pointer = self.state_dir.join("current-launcher.tmp");
    if let Ok(metadata) = fs::symlink_metadata(&temporary_pointer) {
      if metadata.file_type().is_symlink() {
        return Err("refusing symlinked temporary launcher pointer".into());
      }
      fs::remove_file(&temporary_pointer)
        .map_err(|error| format!("could not remove stale temporary launcher pointer: {error}"))?;
    }
    let mut pointer_file = OpenOptions::new()
      .write(true)
      .create_new(true)
      .mode(0o600)
      .open(&temporary_pointer)
      .map_err(|error| format!("could not create temporary launcher pointer: {error}"))?;
    pointer_file
      .write_all(launcher.as_os_str().as_encoded_bytes())
      .map_err(|error| format!("could not persist active vault launcher: {error}"))?;
    drop(pointer_file);
    fs::rename(&temporary_pointer, &pointer)
      .map_err(|error| format!("could not activate prepared vault snapshot: {error}"))?;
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

  fn search_working(&self, query: &str, limit: usize) -> StdResult<Vec<VaultSearchResult>, String> {
    let indexed = self.search_index(query, limit);
    let commit = indexed.as_ref().map(|(commit, _)| commit.as_str());
    let paths = overlay_paths(&self.root, commit)?;
    let mut results = search_paths(&self.root, &paths, query);
    if let Some((_, indexed)) = indexed {
      results.extend(indexed.into_iter().filter(|entry| !paths.contains(&entry.path)));
    }
    results.truncate(limit);
    Ok(results)
  }

  fn search_index(&self, query: &str, limit: usize) -> Option<(String, Vec<VaultSearchResult>)> {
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
    if active.is_none() {
      *active = McpSession::connect(&launcher).ok();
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
      .as_ref()?
      .call_tool("bm_search", &arguments)
      .and_then(|response| parse_search_results(&response, limit))
      .ok();
    if results.is_none() {
      *active = None;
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
      .current_dir(&self.root)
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

impl VaultSearch for VaultService {
  fn status(&self) -> VaultFuture<'_, VaultStatus> {
    Box::pin(async move {
      let _ = self.schedule_refresh(true);
      self.state.lock().map_or_else(
        |_| VaultStatus {
          phase: VaultPhase::Failed,
          ready: false,
          last_error: Some("vault status lock poisoned".into()),
          source_commit: None,
        },
        |state| state.status.clone(),
      )
    })
  }

  fn search(&self, query: String, limit: usize) -> VaultFuture<'_, StdResult<Vec<VaultSearchResult>, String>> {
    Box::pin(async move {
      if query.trim().is_empty() || query.len() > MAX_QUERY_BYTES || query.contains('\0') {
        return Err(format!("query must contain between 1 and {MAX_QUERY_BYTES} bytes"));
      }
      let service = self.clone();
      tokio::task::spawn_blocking(move || service.search_working(&query, limit.clamp(1, MAX_RESULTS)))
        .await
        .map_err(|error| format!("vault search task failed: {error}"))?
    })
  }

  fn read(&self, path: String) -> VaultFuture<'_, StdResult<VaultEntry, String>> {
    let root = self.root.clone();
    Box::pin(async move {
      tokio::task::spawn_blocking(move || read_entry(&root, &path))
        .await
        .map_err(|error| format!("vault read task failed: {error}"))?
    })
  }

  fn edit(&self, path: String) -> VaultFuture<'_, StdResult<VaultDraft, String>> {
    let root = self.root.clone();
    Box::pin(async move {
      tokio::task::spawn_blocking(move || edit_entry(&root, path))
        .await
        .map_err(|error| format!("vault edit task failed: {error}"))?
    })
  }

  fn save(
    &self,
    path: String,
    revision: String,
    body: String,
  ) -> VaultFuture<'_, StdResult<VaultEntry, VaultSaveError>> {
    let root = self.root.clone();
    let edit_lock = Arc::clone(&self.edit_lock);
    Box::pin(async move {
      tokio::task::spawn_blocking(move || {
        let _guard = edit_lock
          .lock()
          .map_err(|_| VaultSaveError::Failure("Vault edit lock poisoned.".into()))?;
        save_entry(&root, &path, &revision, &body)
      })
      .await
      .map_err(|error| VaultSaveError::Failure(format!("Vault save task failed: {error}")))?
    })
  }

  fn refresh(&self) -> VaultFuture<'_, StdResult<(), String>> {
    Box::pin(async move { self.schedule_refresh(false) })
  }
}

async fn connect_snapshot(launcher: PathBuf) -> StdResult<McpSession, String> {
  tokio::task::spawn_blocking(move || {
    let session = McpSession::connect(&launcher)?;
    session.probe()?;
    Ok(session)
  })
  .await
  .map_err(|error| format!("Vault readiness check failed: {error}"))?
}
