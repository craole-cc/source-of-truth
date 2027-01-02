//! Present vault setup and the active vault service through one interface.

use {
  crate::__internal::prelude::*,
  api::{
    Role,
    grants::{
      Access,
      GrantTarget,
    },
  },
};

/// Routes vault requests to a service that can be started after setup.
pub struct SetupService {
  root: PathBuf,
  config: Option<PathBuf>,
  service: Mutex<Option<Arc<VaultService>>>,
  setup_status: Mutex<VaultSetupStatus>,
  pending: Mutex<Option<(String, WebVaultSetupOutcome)>>,
  pending_adoption_preview: Mutex<Option<(VaultAdoptionPreview, [u8; 32])>>,
  setup_lock: AsyncMutex<()>,
  sync_status: Mutex<WebVaultSyncStatus>,
  sync_worker_started: Mutex<bool>,
  setup_prefill: WebVaultSetupPrefill,
}

/// Reads wizard prefill handed over by the website deep link or installer
/// through the process environment (set once at startup by the CLI).
fn setup_prefill_from_env() -> WebVaultSetupPrefill {
  let value = |key: &str| {
    configuration::external(key)
      .ok()
      .filter(|value| !value.trim().is_empty())
  };
  WebVaultSetupPrefill {
    name: value("VAULT_SETUP_NAME"),
    path: value("VAULT_SETUP_PATH"),
    source: value("VAULT_SETUP_SOURCE"),
    seed: value("VAULT_SETUP_SEED"),
    url: value("VAULT_SETUP_URL"),
    owner: value("VAULT_SETUP_OWNER"),
    namespace: value("VAULT_SETUP_NAMESPACE"),
    repository: value("VAULT_SETUP_REPOSITORY"),
  }
}

/// Maps a stored proposal record onto the review page's overview.
fn proposal_overview(record: &api::proposals::ProposalRecord) -> WebProposalOverview {
  WebProposalOverview {
    id: record.id.clone(),
    agent_name: record.agent_name.clone(),
    agent_id: record.agent_id.clone(),
    operation: record.operation.label().to_owned(),
    target_path: record.target_path.clone(),
    visibility: record.visibility,
    area: record.area.clone(),
    status: record.status.label().to_owned(),
    created: record.created,
    decided_at: record.decided_at,
    decision_commit: record.decision_commit.clone(),
    session_label: record.session_label.clone(),
    task_label: record.task_label.clone(),
  }
}

impl SetupService {
  pub fn new(root: PathBuf, config: Option<PathBuf>) -> Self {
    let (status, service) = match probe_vault_setup(&root, config.as_deref()) {
      Ok(VaultSetupState::Missing { .. }) => (VaultSetupStatus::NotConfigured, None),
      Ok(VaultSetupState::Ready { path }) => (
        VaultSetupStatus::Configured { path, remote_url: None },
        Some(Arc::new(config.as_deref().map_or_else(
          || VaultService::new(root.clone()),
          |path| VaultService::with_config(root.clone(), Some(path)),
        ))),
      ),
      Err(error) => (
        VaultSetupStatus::Failed {
          detail: error.to_string(),
        },
        Some(Arc::new(config.as_deref().map_or_else(
          || VaultService::new(root.clone()),
          |path| VaultService::with_config(root.clone(), Some(path)),
        ))),
      ),
    };
    let sync_status = match &status {
      VaultSetupStatus::NotConfigured => WebVaultSyncStatus {
        phase: WebVaultSyncPhase::NotConfigured,
        destination: None,
        detail: "Set up a vault to turn on sync.".into(),
        last_attempt_unix_seconds: None,
      },
      VaultSetupStatus::Configured { remote_url, .. } => WebVaultSyncStatus {
        phase: WebVaultSyncPhase::Pending,
        destination: remote_url.clone(),
        detail: "Sync has not run yet.".into(),
        last_attempt_unix_seconds: None,
      },
      VaultSetupStatus::Failed { detail } => WebVaultSyncStatus {
        phase: WebVaultSyncPhase::Failed,
        destination: None,
        detail: detail.clone(),
        last_attempt_unix_seconds: None,
      },
    };
    Self {
      root,
      config,
      service: Mutex::new(service),
      setup_status: Mutex::new(status),
      pending: Mutex::new(None),
      pending_adoption_preview: Mutex::new(None),
      setup_lock: AsyncMutex::new(()),
      sync_status: Mutex::new(sync_status),
      sync_worker_started: Mutex::new(false),
      setup_prefill: super::setup::offered_setup_prefill().unwrap_or_else(setup_prefill_from_env),
    }
  }

  /// Runs one sync pass over the configured vault and records its status.
  pub async fn sync_configured_vault(&self) -> StdResult<WebVaultSyncOutcome, String> {
    let path = match self.setup_status.lock() {
      Ok(status) => match &*status {
        VaultSetupStatus::Configured { path, .. } => path.clone(),
        _ => return Err("Set up a vault before syncing.".into()),
      },
      Err(_) => return Err("vault setup lock poisoned".into()),
    };
    let outcome = match crate::vault::setup::sync_vault(&path).await {
      Ok(outcome) => outcome,
      Err(error) => {
        let detail = error.web_message();
        self.store_sync_status(WebVaultSyncPhase::Failed, None, detail.clone());
        return Err(detail);
      }
    };
    let phase = match outcome.phase {
      crate::vault::setup::VaultSyncPhase::Synced => WebVaultSyncPhase::Synced,
      crate::vault::setup::VaultSyncPhase::LocalOnly => WebVaultSyncPhase::LocalOnly,
      crate::vault::setup::VaultSyncPhase::Pending => WebVaultSyncPhase::Pending,
      crate::vault::setup::VaultSyncPhase::Conflict => WebVaultSyncPhase::Conflict,
      crate::vault::setup::VaultSyncPhase::Failed => WebVaultSyncPhase::Failed,
    };
    self.store_sync_status(phase, outcome.destination.clone(), outcome.detail.clone());
    Ok(WebVaultSyncOutcome {
      phase,
      committed: outcome.committed,
      pushed: outcome.pushed,
      destination: outcome.destination,
      detail: outcome.detail,
    })
  }

  fn store_sync_status(&self, phase: WebVaultSyncPhase, destination: Option<String>, detail: String) {
    let attempted = std::time::SystemTime::now()
      .duration_since(std::time::UNIX_EPOCH)
      .ok()
      .map(|elapsed| elapsed.as_secs());
    if let Ok(mut status) = self.sync_status.lock() {
      *status = WebVaultSyncStatus {
        phase,
        destination,
        detail,
        last_attempt_unix_seconds: attempted,
      };
    }
  }

  /// Starts the background sync loop: an immediate pass, then one every
  /// thirty seconds, backing off to five minutes while the destination
  /// keeps failing or stays conflicted. Idempotent.
  pub fn start_sync_worker(self: &Arc<Self>) {
    let Ok(mut started) = self.sync_worker_started.lock() else {
      return;
    };
    if *started {
      return;
    }
    *started = true;
    drop(started);
    let service = self.clone();
    tokio::task::spawn(async move {
      let mut delay = Duration::from_secs(1);
      loop {
        match service.sync_configured_vault().await {
          Ok(outcome) => {
            delay = match outcome.phase {
              WebVaultSyncPhase::Synced | WebVaultSyncPhase::LocalOnly | WebVaultSyncPhase::NotConfigured => {
                Duration::from_secs(30)
              }
              WebVaultSyncPhase::Pending => Duration::from_secs(5),
              WebVaultSyncPhase::Conflict | WebVaultSyncPhase::Failed => {
                std::cmp::min(delay * 2, Duration::from_secs(300))
              }
            };
          }
          Err(_) => {
            delay = std::cmp::min(delay * 2, Duration::from_secs(300));
          }
        }
        sleep(delay).await;
      }
    });
  }

  /// Refuses adoption when this service's explicit config file lies inside the adopted tree.
  fn ensure_config_outside_adopted(&self, adopted_path: &Path) -> Result<()> {
    crate::vault::setup::validate_vault_config_outside(adopted_path, self.config.as_deref())
  }

  /// Binds the §8 proposal service to the selected vault, exactly as
  /// the CLI review commands do; the web page only ever decides, it
  /// never submits (submission stays with authenticated agents).
  fn proposal_service(&self) -> StdResult<super::ProposalService, String> {
    let location = content::working::VaultLocation::resolve(&self.root, self.config.as_deref())
      .map_err(|error| error.to_string())?;
    Ok(super::ProposalService::new(location.dir, self.config.clone()))
  }

  /// Consumes the stored preview for adoption confirmation.
  ///
  /// Confirmation is bound to the exact preview the caller reviewed: a fresh inventory must
  /// still match it (same resolved path, backup path, entries, counts, and bytes), or adoption
  /// is refused and the caller must preview again. The preview is single-use.
  fn consume_matching_adoption_preview(&self, path: &Path) -> Result<[u8; 32]> {
    let stored = self
      .pending_adoption_preview
      .lock()
      .map_err(|poisoned| {
        drop(poisoned);
        Error::LockPoisoned {
          resource: "vault setup",
        }
      })?
      .take()
      .ok_or(Error::VaultAdoptionPreviewRequired)?;
    let (fresh_preview, fresh_digest) = crate::vault::setup::preview_vault_adoption_with_snapshot(&self.root, path)?;
    if (fresh_preview, fresh_digest) != stored {
      return Err(Error::VaultAdoptionPreviewChanged {
        path: path.to_path_buf(),
      });
    }
    Ok(fresh_digest)
  }

  fn active_typed(&self) -> Result<Arc<VaultService>> {
    self
      .service
      .lock()
      .map_err(|poisoned| {
        drop(poisoned.into_inner());
        Error::LockPoisoned {
          resource: "vault service",
        }
      })?
      .clone()
      .ok_or(Error::VaultServiceUnavailable)
  }
}

impl Store for SetupService {
  fn search(&self, principal: &Principal, query: Query) -> VaultFuture<'_, StdResult<Vec<Hit>, ApiError>> {
    let principal = principal.clone();
    Box::pin(async move {
      self
        .active_typed()
        .map_err(|error| ApiError::internal(error.web_message()))?
        .search(&principal, query)
        .await
    })
  }

  fn read(&self, principal: &Principal, id: EntryId) -> VaultFuture<'_, StdResult<Entry, ApiError>> {
    let principal = principal.clone();
    Box::pin(async move {
      self
        .active_typed()
        .map_err(|error| ApiError::internal(error.web_message()))?
        .read(&principal, id)
        .await
    })
  }

  fn save(&self, principal: &Principal, draft: Draft) -> VaultFuture<'_, StdResult<Entry, ApiError>> {
    let principal = principal.clone();
    Box::pin(async move {
      self
        .active_typed()
        .map_err(|error| ApiError::internal(error.web_message()))?
        .save(&principal, draft)
        .await
    })
  }

  fn set_visibility(
    &self,
    principal: &Principal,
    id: EntryId,
    to: Visibility,
    revision: Revision,
  ) -> VaultFuture<'_, StdResult<Entry, ApiError>> {
    let principal = principal.clone();
    Box::pin(async move {
      self
        .active_typed()
        .map_err(|error| ApiError::internal(error.web_message()))?
        .set_visibility(&principal, id, to, revision)
        .await
    })
  }

  fn delete(&self, principal: &Principal, id: EntryId) -> VaultFuture<'_, StdResult<(), ApiError>> {
    let principal = principal.clone();
    Box::pin(async move {
      self
        .active_typed()
        .map_err(|error| ApiError::internal(error.web_message()))?
        .delete(&principal, id)
        .await
    })
  }

  fn status(&self) -> VaultFuture<'_, Status> {
    Box::pin(async move {
      match self.active_typed() {
        Ok(service) => service.status().await,
        Err(error) => Status {
          phase: Phase::Failed,
          ready: false,
          last_error: Some(error.web_message()),
          source_commit: None,
        },
      }
    })
  }

  fn refresh(&self, principal: &Principal) -> VaultFuture<'_, StdResult<(), ApiError>> {
    let principal = principal.clone();
    Box::pin(async move {
      self
        .active_typed()
        .map_err(|error| ApiError::internal(error.web_message()))?
        .refresh(&principal)
        .await
    })
  }
}

impl VaultSearch for SetupService {
  fn setup_status(&self) -> VaultFuture<'_, VaultSetupStatus> {
    Box::pin(async move {
      self.setup_status.lock().map_or_else(
        |_| VaultSetupStatus::Failed {
          detail: "vault setup lock poisoned".into(),
        },
        |status| status.clone(),
      )
    })
  }

  fn setup(&self, request: WebVaultSetupRequest) -> VaultFuture<'_, StdResult<WebVaultSetupOutcome, String>> {
    self.setup_with_seed(request, None)
  }

  #[allow(clippy::too_many_lines)] // scenario setup reads top-to-bottom like the request it mirrors
  fn setup_with_seed(
    &self,
    request: WebVaultSetupRequest,
    seed_choice: Option<bool>,
  ) -> VaultFuture<'_, StdResult<WebVaultSetupOutcome, String>> {
    Box::pin(async move {
      let _guard = self.setup_lock.lock().await;
      // Adopting an existing repository is also available from a configured vault: it is the
      // deliberate way to switch the selected vault to an external repository, after the
      // config-name check below and the core confirmation gate.
      let adopting = matches!(request.source, WebVaultSetupSource::ExistingRepository { .. });
      let built_in_default = if adopting {
        self
          .pending_adoption_preview
          .lock()
          .map_err(|poisoned| {
            drop(poisoned);
            Error::LockPoisoned {
              resource: "vault setup",
            }
            .web_message()
          })?
          .as_ref()
          .is_some_and(|(preview, _)| preview.top_level_entries.is_empty())
      } else {
        !matches!(request.source, WebVaultSetupSource::Clone { .. })
      };
      let seed = match seed_choice {
        Some(seed) => seed,
        None => crate::vault::setup::vault_seed_default(self.config.as_deref())
          .map_err(|error| error.web_message())?
          .unwrap_or(built_in_default),
      };
      if !adopting
        && !matches!(
          *self.setup_status.lock().map_err(|poisoned| {
            drop(poisoned);
            Error::LockPoisoned {
              resource: "vault setup",
            }
            .web_message()
          })?,
          VaultSetupStatus::NotConfigured
        )
      {
        return Err(Error::VaultSetupNotMissing.web_message());
      }
      let path = normalize_vault_setup_path(&self.root, &request.path).map_err(|error| error.web_message())?;
      validate_vault_config_name(self.config.as_deref(), &request.name, &path).map_err(|error| error.web_message())?;
      if matches!(request.source, WebVaultSetupSource::ExistingRepository { .. }) {
        self
          .ensure_config_outside_adopted(&path)
          .map_err(|error| error.web_message())?;
      }
      let pending = self
        .pending
        .lock()
        .map_err(|poisoned| {
          drop(poisoned);
          Error::LockPoisoned {
            resource: "vault setup",
          }
          .web_message()
        })?
        .clone();
      let mut outcome = if let Some((name, outcome)) = pending {
        if name != request.name || outcome.path != path {
          return Err(Error::VaultSetupPendingMismatch { path: outcome.path }.web_message());
        }
        outcome
      } else {
        let expected_digest = if matches!(request.source, WebVaultSetupSource::ExistingRepository { .. }) {
          Some(
            self
              .consume_matching_adoption_preview(&path)
              .map_err(|error| error.web_message())?,
          )
        } else {
          None
        };
        let source = match request.source {
          WebVaultSetupSource::Local => VaultSetupSource::Local,
          WebVaultSetupSource::ExistingRepository { confirmed } => VaultSetupSource::ExistingRepository {
            confirmed,
            expected_digest,
          },
          WebVaultSetupSource::Clone { url } => VaultSetupSource::Clone { url },
          WebVaultSetupSource::GitHub { owner, repository } => VaultSetupSource::GitHub { owner, repository },
          WebVaultSetupSource::GitLab { namespace, repository } => VaultSetupSource::GitLab { namespace, repository },
          WebVaultSetupSource::GoogleDrive => VaultSetupSource::GoogleDrive,
        };
        let result = setup_vault(
          &self.root,
          VaultSetupRequest {
            name: request.name.clone(),
            path,
            source,
          },
        )
        .await
        .map_err(|error| error.web_message())?;
        let outcome = WebVaultSetupOutcome {
          path: result.path,
          remote_url: result.remote_url,
          backup_path: result.backup_path,
          seed_summary: None,
        };
        *self.pending.lock().map_err(|poisoned| {
          drop(poisoned);
          Error::LockPoisoned {
            resource: "vault setup",
          }
          .web_message()
        })? = Some((request.name.clone(), outcome.clone()));
        outcome
      };
      if seed {
        outcome.seed_summary = Some(super::seed::install(&outcome.path).map_err(|error| {
          Error::VaultSetupSeedFailed {
            path: outcome.path.clone(),
            source: Box::new(error),
          }
          .web_message()
        })?);
      }
      crate::vault::setup::save_vault_config_with_seed(
        self.config.as_deref(),
        &request.name,
        &outcome.path,
        Some(seed),
      )
      .map_err(|error| {
        Error::VaultSetupConfigSaveFailed {
          path: outcome.path.clone(),
          remote_url: outcome.remote_url.clone(),
          source: Box::new(error),
        }
        .web_message()
      })?;
      *self.pending.lock().map_err(|poisoned| {
        drop(poisoned);
        Error::LockPoisoned {
          resource: "vault setup",
        }
        .web_message()
      })? = None;
      let service = Arc::new(VaultService::with_config(self.root.clone(), self.config.as_deref()));
      *self.service.lock().map_err(|poisoned| {
        drop(poisoned);
        Error::LockPoisoned {
          resource: "vault service",
        }
        .web_message()
      })? = Some(service);
      *self.setup_status.lock().map_err(|poisoned| {
        drop(poisoned);
        Error::LockPoisoned {
          resource: "vault setup",
        }
        .web_message()
      })? = VaultSetupStatus::Configured {
        path: outcome.path.clone(),
        remote_url: outcome.remote_url.clone(),
      };
      // Report (never fail setup on) the first sync state: seed entries and
      // the baseline commit should reach the chosen destination right away.
      let _ = self.sync_configured_vault().await;
      Ok(outcome)
    })
  }

  fn setup_prefill(&self) -> VaultFuture<'_, WebVaultSetupPrefill> {
    let prefill = self.setup_prefill.clone();
    Box::pin(async move { prefill })
  }

  fn sync_status(&self) -> VaultFuture<'_, WebVaultSyncStatus> {
    Box::pin(async move {
      self.sync_status.lock().map_or_else(
        |_| WebVaultSyncStatus {
          phase: WebVaultSyncPhase::Failed,
          destination: None,
          detail: "vault sync lock poisoned".into(),
          last_attempt_unix_seconds: None,
        },
        |status| status.clone(),
      )
    })
  }

  fn sync_now(&self) -> VaultFuture<'_, StdResult<WebVaultSyncOutcome, String>> {
    Box::pin(async move { self.sync_configured_vault().await })
  }

  fn adoption_preview(&self, path: PathBuf) -> VaultFuture<'_, StdResult<WebVaultAdoptionPreview, String>> {
    Box::pin(async move {
      // Preview is read-only, so it is available whether or not a vault is already configured.
      let adopted_path = normalize_vault_setup_path(&self.root, &path).map_err(|error| error.web_message())?;
      self
        .ensure_config_outside_adopted(&adopted_path)
        .map_err(|error| error.web_message())?;
      let (preview, digest) = crate::vault::setup::preview_vault_adoption_with_snapshot(&self.root, &path)
        .map_err(|error| error.web_message())?;
      *self.pending_adoption_preview.lock().map_err(|poisoned| {
        drop(poisoned);
        Error::LockPoisoned {
          resource: "vault setup",
        }
        .web_message()
      })? = Some((preview.clone(), digest));
      Ok(WebVaultAdoptionPreview {
        path: preview.path,
        backup_path: preview.backup_path,
        top_level_entries: preview.top_level_entries,
        files: preview.files,
        directories: preview.directories,
        symlinks: preview.symlinks,
        bytes: preview.bytes,
      })
    })
  }

  fn seed_starter(&self) -> VaultFuture<'_, StdResult<String, String>> {
    Box::pin(async move {
      let _guard = self.setup_lock.lock().await;
      let location = content::working::VaultLocation::resolve(&self.root, self.config.as_deref())
        .map_err(|error| error.to_string())?;
      let (added, existing) = super::seed::install(&location.dir).map_err(|error| error.web_message())?;
      self
        .active_typed()
        .map_err(|error| error.web_message())?
        .refresh(&Principal::owner())
        .await
        .map_err(|error| {
          Error::VaultSeedRefreshFailed {
            added,
            existing,
            detail: error.message,
          }
          .web_message()
        })?;
      let _ = self.sync_configured_vault().await;
      Ok(format!(
        "Starter entries installed: {added} added, {existing} existing paths kept. Existing files were not replaced. Vault validation has not run."
      ))
    })
  }

  fn validate(&self) -> VaultFuture<'_, StdResult<String, String>> {
    Box::pin(async move {
      self
        .active_typed()
        .map_err(|error| error.web_message())?
        .validate()
        .await
    })
  }

  fn connection_command(&self) -> VaultFuture<'_, Option<String>> {
    Box::pin(async move { self.active_typed().ok()?.connection_command().await })
  }
  fn connection_error(&self) -> VaultFuture<'_, Option<String>> {
    Box::pin(async move {
      match self.active_typed() {
        Ok(service) => service.connection_error().await,
        Err(error) => Some(error.web_message()),
      }
    })
  }
  fn verify_connection(&self) -> VaultFuture<'_, StdResult<String, String>> {
    Box::pin(async move {
      self
        .active_typed()
        .map_err(|error| error.web_message())?
        .verify_connection()
        .await
    })
  }
  fn connect_clients(&self) -> VaultFuture<'_, Vec<ConnectClientStatus>> {
    Box::pin(async move {
      match self.active_typed() {
        Ok(service) => service.connect_clients().await,
        Err(_) => Vec::new(),
      }
    })
  }
  fn connect_client_action(&self, client: ConnectClient, install: bool) -> VaultFuture<'_, StdResult<String, String>> {
    Box::pin(async move {
      self
        .active_typed()
        .map_err(|error| error.web_message())?
        .connect_client_action(client, install)
        .await
    })
  }
  fn invite_create(
    &self,
    label: Option<String>,
    role: Role,
    expires_at: Option<u64>,
  ) -> VaultFuture<'_, StdResult<WebCreatedInvite, String>> {
    Box::pin(async move {
      self
        .active_typed()
        .map_err(|error| error.web_message())?
        .invite_create(label, role, expires_at)
        .await
    })
  }
  fn invite_preview(&self, opaque: &str) -> VaultFuture<'_, Option<WebInviteSummary>> {
    let opaque = opaque.to_owned();
    Box::pin(async move {
      match self.active_typed() {
        Ok(service) => service.invite_preview(&opaque).await,
        Err(_) => None,
      }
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
      self
        .active_typed()
        .map_err(|error| error.web_message())?
        .invite_redeem(&opaque, email, password)
        .await
    })
  }
  fn collaborator_sign_in(
    &self,
    email: String,
    password: String,
  ) -> VaultFuture<'_, StdResult<WebSignedInInvite, String>> {
    Box::pin(async move {
      self
        .active_typed()
        .map_err(|error| error.web_message())?
        .collaborator_sign_in(email, password)
        .await
    })
  }
  fn invites(&self) -> VaultFuture<'_, Vec<WebInviteSummary>> {
    Box::pin(async move {
      match self.active_typed() {
        Ok(service) => service.invites().await,
        Err(_) => Vec::new(),
      }
    })
  }
  fn invite_revoke(&self, id: &str) -> VaultFuture<'_, StdResult<bool, String>> {
    let id = id.to_owned();
    Box::pin(async move {
      self
        .active_typed()
        .map_err(|error| error.web_message())?
        .invite_revoke(&id)
        .await
    })
  }
  fn collaborator_sessions(&self) -> VaultFuture<'_, Vec<WebCollaboratorSession>> {
    Box::pin(async move {
      match self.active_typed() {
        Ok(service) => service.collaborator_sessions().await,
        Err(_) => Vec::new(),
      }
    })
  }
  fn revoke_collaborator_session(&self, id: &str) -> VaultFuture<'_, StdResult<bool, String>> {
    let id = id.to_owned();
    Box::pin(async move {
      self
        .active_typed()
        .map_err(|error| error.web_message())?
        .revoke_collaborator_session(&id)
        .await
    })
  }
  fn grant_create(
    &self,
    subject: String,
    target: GrantTarget,
    access: Access,
  ) -> VaultFuture<'_, StdResult<WebGrantSummary, String>> {
    Box::pin(async move {
      self
        .active_typed()
        .map_err(|error| error.web_message())?
        .grant_create(subject, target, access)
        .await
    })
  }
  fn grants(&self) -> VaultFuture<'_, Vec<WebGrantSummary>> {
    Box::pin(async move {
      match self.active_typed() {
        Ok(service) => service.grants().await,
        Err(_) => Vec::new(),
      }
    })
  }
  fn grant_revoke(&self, id: &str) -> VaultFuture<'_, StdResult<bool, String>> {
    let id = id.to_owned();
    Box::pin(async move {
      self
        .active_typed()
        .map_err(|error| error.web_message())?
        .grant_revoke(&id)
        .await
    })
  }
  fn proposals(&self) -> VaultFuture<'_, Vec<WebProposalOverview>> {
    Box::pin(async move {
      let Ok(service) = self.proposal_service() else {
        return Vec::new();
      };
      tokio::task::spawn_blocking(move || {
        service
          .list()
          .map_or_default(|records| records.iter().map(proposal_overview).collect::<Vec<_>>())
      })
      .await
      .unwrap_or_default()
    })
  }

  fn proposal_diff(&self, id: &str) -> VaultFuture<'_, StdResult<String, String>> {
    let id = id.to_owned();
    Box::pin(async move {
      let service = self.proposal_service()?;
      tokio::task::spawn_blocking(move || service.diff(&id).map_err(|error| error.to_string()))
        .await
        .map_err(|error| error.to_string())?
    })
  }

  fn proposal_approve(&self, id: &str) -> VaultFuture<'_, StdResult<WebProposalOverview, String>> {
    let id = id.to_owned();
    Box::pin(async move {
      let service = self.proposal_service()?;
      tokio::task::spawn_blocking(move || {
        service
          .approve(&id)
          .map(|record| proposal_overview(&record))
          .map_err(|error| error.to_string())
      })
      .await
      .map_err(|error| error.to_string())?
    })
  }

  fn proposal_reject(&self, id: &str) -> VaultFuture<'_, StdResult<WebProposalOverview, String>> {
    let id = id.to_owned();
    Box::pin(async move {
      let service = self.proposal_service()?;
      tokio::task::spawn_blocking(move || {
        service
          .reject(&id)
          .map(|record| proposal_overview(&record))
          .map_err(|error| error.to_string())
      })
      .await
      .map_err(|error| error.to_string())?
    })
  }

  fn local_service_status(&self) -> VaultFuture<'_, LocalServiceStatus> {
    Box::pin(async move {
      match self.active_typed() {
        Ok(service) => service.local_service_status().await,
        Err(error) => LocalServiceStatus {
          phase: LocalServicePhase::Unsupported,
          enabled: false,
          active: false,
          detail: error.web_message(),
        },
      }
    })
  }
  fn local_service_action(&self, enable: bool) -> VaultFuture<'_, StdResult<String, String>> {
    Box::pin(async move {
      self
        .active_typed()
        .map_err(|error| error.web_message())?
        .local_service_action(enable)
        .await
    })
  }
}

#[cfg(test)]
mod tests {
  use {
    super::*,
    std::time::{
      SystemTime,
      UNIX_EPOCH,
    },
  };
  static TEST_ROOT_SEQUENCE: AtomicU64 = AtomicU64::new(0);

  struct TestRoot(PathBuf);

  impl TestRoot {
    fn new() -> Self {
      for _ in 0..100 {
        let nonce = SystemTime::now()
          .duration_since(UNIX_EPOCH)
          .expect("clock should be after epoch")
          .as_nanos();
        let sequence = TEST_ROOT_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("setup-service-{}-{nonce}-{sequence}", std::process::id()));
        match std::fs::create_dir(&path) {
          Ok(()) => return Self(path),
          Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
          Err(error) => panic!("test root should be created: {error}"),
        }
      }
      panic!("could not allocate a unique test root")
    }

    fn service(&self) -> SetupService {
      let config = self.0.join("config.toml");
      std::fs::write(&config, "").expect("empty config should be written");
      SetupService::new(self.0.clone(), Some(config))
    }

    fn service_with_config(&self, config: &Path) -> SetupService {
      if !config.exists() {
        std::fs::write(config, "").expect("empty config should be written");
      }
      SetupService::new(self.0.clone(), Some(config.to_path_buf()))
    }

    fn repository(&self) -> PathBuf {
      let repository = self.0.join("existing-repository");
      std::fs::create_dir_all(&repository).expect("repository should be created");
      Command::new("git")
        .args(["init", "--quiet"])
        .current_dir(&repository)
        .status()
        .expect("git init should run");
      std::fs::write(repository.join("notes.txt"), "notes\n").expect("note should be written");
      repository
    }
  }

  impl Drop for TestRoot {
    fn drop(&mut self) {
      let _ = std::fs::remove_dir_all(&self.0);
    }
  }

  fn adoption_request(path: &Path) -> WebVaultSetupRequest {
    WebVaultSetupRequest {
      name: "adopted".into(),
      path: path.to_path_buf(),
      source: WebVaultSetupSource::ExistingRepository { confirmed: true },
    }
  }

  #[tokio::test]
  async fn owner_review_delegates_to_the_proposal_service() {
    if configuration::env_os("VAULT_ROOT").is_some_and(|value| !value.is_empty()) {
      return;
    }
    let root = TestRoot::new();
    let base = &root.0;
    let vault = base.join("vault");
    std::fs::create_dir_all(vault.join("internal/memory/facts")).expect("vault dirs");
    let git = |args: &[&str]| {
      let output = std::process::Command::new("git")
        .arg("-C")
        .arg(&vault)
        .args(args)
        .output()
        .expect("git runs");
      assert!(
        output.status.success(),
        "git {args:?} failed: {}",
        String::from_utf8_lossy(&output.stderr)
      );
      String::from_utf8_lossy(&output.stdout).trim().to_owned()
    };
    git(&["init", "-q"]);
    git(&["config", "user.name", "Owner"]);
    git(&["config", "user.email", "owner@localhost"]);
    let entry = "---\nid: fact-existing\ntype: fact\ntitle: Existing\ncreated: 2026-12-31\nmodified: 2026-12-31\nauthor: manual\nsource_tool: manual\nvisibility: internal\nlifecycle: active\ntags: []\n---\n\nV1 body\n";
    std::fs::write(vault.join("internal/memory/facts/existing.md"), entry).expect("seed entry");
    git(&["add", "--", "."]);
    git(&["commit", "-q", "-m", "seed"]);
    let config = base.join("config.toml");
    std::fs::write(
      &config,
      format!("default = 'test'\n\n[vaults.test]\npath = '{}'\n", vault.display()),
    )
    .expect("config");
    let proposals = super::super::ProposalService::new(vault.clone(), Some(config.clone()));
    let identity = api::agents::AgentIdentity {
      id: "agent-1".to_owned(),
      name: "researcher".to_owned(),
      mode: api::agents::AgentMode::ProposeOnly,
      visibilities: vec![api::Visibility::Internal],
      areas: vec!["memory".to_owned()],
    };
    let proposed = entry
      .replace("fact-existing", "fact-web-smoke")
      .replace("Existing", "Web Smoke")
      .replace("V1 body", "PROPOSED via web review");
    let record = proposals
      .submit(
        &identity,
        &super::super::SubmitProposal {
          content: proposed,
          target_path: "internal/memory/facts/web-smoke.md".to_owned(),
          idempotency_key: None,
          session_label: Some("s-1".to_owned()),
          task_label: None,
        },
      )
      .expect("submit proposal");
    // The canonical vault is untouched until the owner decides.
    assert!(!vault.join("internal/memory/facts/web-smoke.md").exists());

    let service = SetupService::new(base.clone(), Some(config));
    let listed = service.proposals().await;
    assert_eq!(listed.len(), 1, "one proposal listed: {listed:?}");
    assert_eq!(listed[0].id, record.id);
    assert_eq!(listed[0].agent_name, "researcher");
    assert_eq!(listed[0].status, "pending");
    let diff = service.proposal_diff(&record.id).await.expect("diff");
    assert!(diff.contains("PROPOSED via web review"), "diff shows proposal: {diff}");

    let decided = service.proposal_approve(&record.id).await.expect("approve");
    assert_eq!(decided.status, "approved");
    assert!(vault.join("internal/memory/facts/web-smoke.md").exists());
  }

  #[tokio::test]
  async fn adoption_without_a_preview_is_refused_without_changes() {
    if configuration::env_os("VAULT_ROOT").is_some_and(|value| !value.is_empty()) {
      return; // Binding tests assume no vault is preselected through the environment.
    }
    let root = TestRoot::new();
    let repository = root.repository();
    let service = root.service();

    let error = service
      .setup(adoption_request(&repository))
      .await
      .expect_err("adoption without preview should be refused");

    assert!(
      error
        .to_lowercase()
        .contains("preview this repository before confirming adoption"),
      "{error}"
    );
    assert_eq!(
      std::fs::read_to_string(repository.join("notes.txt")).unwrap(),
      "notes\n"
    );
    assert!(!repository.join(configuration::BACKUP_DIR_NAME).exists());
  }

  #[tokio::test]
  async fn adoption_refuses_an_explicit_config_inside_the_repository() {
    if configuration::env_os("VAULT_ROOT").is_some_and(|value| !value.is_empty()) {
      return;
    }
    let root = TestRoot::new();
    let repository = root.repository();
    // The config path need not exist yet; its location alone must refuse adoption.
    let service = root.service_with_config(&repository.join("config.toml"));

    let preview_error = service
      .adoption_preview(repository.clone())
      .await
      .expect_err("preview should refuse a config file inside the repository");
    assert!(preview_error.contains("config file"), "{preview_error}");
    assert!(preview_error.contains("inside the repository"), "{preview_error}");

    let setup_error = service
      .setup(adoption_request(&repository))
      .await
      .expect_err("setup should refuse a config file inside the repository");
    assert!(setup_error.contains("inside the repository"), "{setup_error}");
    assert_eq!(
      std::fs::read_to_string(repository.join("notes.txt")).unwrap(),
      "notes\n"
    );
    assert!(!repository.join(configuration::BACKUP_DIR_NAME).exists());
  }

  #[tokio::test]
  async fn adoption_with_a_matching_preview_succeeds() {
    if configuration::env_os("VAULT_ROOT").is_some_and(|value| !value.is_empty()) {
      return; // Binding tests assume no vault is preselected through the environment.
    }
    let root = TestRoot::new();
    let repository = root.repository();
    let service = root.service();
    let preview = service
      .adoption_preview(repository.clone())
      .await
      .expect("repository should be previewable");
    assert_eq!(
      preview.backup_path,
      Some(repository.join(configuration::BACKUP_DIR_NAME))
    );

    let outcome = service
      .setup(adoption_request(&repository))
      .await
      .expect("adoption with a matching preview should succeed");

    assert_eq!(outcome.path, repository);
    assert_eq!(
      outcome.backup_path,
      Some(repository.join(configuration::BACKUP_DIR_NAME))
    );
    assert_eq!(
      std::fs::read_to_string(repository.join(format!("{}/notes.txt", configuration::BACKUP_DIR_NAME))).unwrap(),
      "notes\n"
    );
    assert!(!repository.join("notes.txt").exists());
    assert!(!repository.join("public/rules/rust/core.md").exists());
    assert!(!repository.join("public/skills/commit-messages.md").exists());
    assert!(root.0.join("config.toml").exists());
    assert_eq!(
      service.setup_status().await,
      VaultSetupStatus::Configured {
        path: repository,
        remote_url: None,
      }
    );
  }

  #[tokio::test]
  async fn adoption_after_same_length_rewrite_with_restored_mtime_is_refused() {
    if configuration::env_os("VAULT_ROOT").is_some_and(|value| !value.is_empty()) {
      return;
    }
    let root = TestRoot::new();
    let repository = root.repository();
    let service = root.service();
    let notes = repository.join("notes.txt");
    let metadata = std::fs::symlink_metadata(&notes).expect("note metadata should be read");
    let (seconds, nanos) = (metadata.mtime(), metadata.mtime_nsec());
    service
      .adoption_preview(repository.clone())
      .await
      .expect("repository should be previewable");
    // Same length, different content, original timestamps restored: only the content
    // fingerprint in the bound snapshot can detect this edit.
    std::fs::write(&notes, "n0tes\n").expect("note should be rewritten");
    let restored = SystemTime::UNIX_EPOCH
      + std::time::Duration::new(
        u64::try_from(seconds).unwrap_or_default(),
        u32::try_from(nanos).unwrap_or_default(),
      );
    let notes_file = std::fs::OpenOptions::new()
      .write(true)
      .open(&notes)
      .expect("open notes to restore timestamps");
    notes_file
      .set_times(std::fs::FileTimes::new().set_accessed(restored).set_modified(restored))
      .expect("restore notes timestamps");

    let error = service
      .setup(adoption_request(&repository))
      .await
      .expect_err("rewritten repository should be refused");

    assert!(error.contains("changed since it was previewed"), "{error}");
    assert_eq!(std::fs::read_to_string(&notes).unwrap(), "n0tes\n");
    assert!(!repository.join(configuration::BACKUP_DIR_NAME).exists());
  }

  #[tokio::test]
  async fn adoption_after_repository_changes_since_preview_is_refused() {
    if configuration::env_os("VAULT_ROOT").is_some_and(|value| !value.is_empty()) {
      return; // Binding tests assume no vault is preselected through the environment.
    }
    let root = TestRoot::new();
    let repository = root.repository();
    let service = root.service();
    service
      .adoption_preview(repository.clone())
      .await
      .expect("repository should be previewable");
    std::fs::write(repository.join("extra.txt"), "extra\n").expect("extra file should be written");

    let error = service
      .setup(adoption_request(&repository))
      .await
      .expect_err("changed repository should be refused");

    assert!(error.contains("changed since it was previewed"), "{error}");
    assert_eq!(
      std::fs::read_to_string(repository.join("notes.txt")).unwrap(),
      "notes\n"
    );
    assert_eq!(
      std::fs::read_to_string(repository.join("extra.txt")).unwrap(),
      "extra\n"
    );
    assert!(!repository.join(configuration::BACKUP_DIR_NAME).exists());
  }

  #[tokio::test]
  async fn adoption_after_backup_path_is_taken_is_refused() {
    if configuration::env_os("VAULT_ROOT").is_some_and(|value| !value.is_empty()) {
      return; // Binding tests assume no vault is preselected through the environment.
    }
    let root = TestRoot::new();
    let repository = root.repository();
    let service = root.service();
    service
      .adoption_preview(repository.clone())
      .await
      .expect("repository should be previewable");
    std::fs::create_dir(repository.join(configuration::BACKUP_DIR_NAME)).expect("backup folder should be created");

    let error = service
      .setup(adoption_request(&repository))
      .await
      .expect_err("taken backup path should be refused");

    assert!(error.contains("changed since it was previewed"), "{error}");
    assert_eq!(
      std::fs::read_to_string(repository.join("notes.txt")).unwrap(),
      "notes\n"
    );
    assert!(
      !repository
        .join(format!("{}-1", configuration::BACKUP_DIR_NAME))
        .exists()
    );
  }
}
