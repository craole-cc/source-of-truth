//! Present vault setup and the active vault service through one interface.

use crate::__internal::prelude::*;

/// Routes vault requests to a service that can be started after setup.
pub struct SetupService {
  root: PathBuf,
  config: Option<PathBuf>,
  service: Mutex<Option<Arc<VaultService>>>,
  setup_status: Mutex<VaultSetupStatus>,
  pending: Mutex<Option<(String, WebVaultSetupOutcome)>>,
  setup_lock: AsyncMutex<()>,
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
    Self {
      root,
      config,
      service: Mutex::new(service),
      setup_status: Mutex::new(status),
      pending: Mutex::new(None),
      setup_lock: AsyncMutex::new(()),
    }
  }

  fn active(&self) -> StdResult<Arc<VaultService>, String> {
    self
      .service
      .lock()
      .map_err(|_| "vault service lock poisoned".to_owned())?
      .clone()
      .ok_or_else(|| "Set up a vault first.".into())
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
    Box::pin(async move {
      let _guard = self.setup_lock.lock().await;
      if !matches!(
        *self.setup_status.lock().map_err(|_| "vault setup lock poisoned")?,
        VaultSetupStatus::NotConfigured
      ) {
        return Err("Vault setup is only available when the selected vault is missing.".into());
      }
      let path = normalize_vault_setup_path(&self.root, &request.path).map_err(|error| error.to_string())?;
      validate_vault_config_name(self.config.as_deref(), &request.name, &path).map_err(|error| error.to_string())?;
      let pending = self.pending.lock().map_err(|_| "vault setup lock poisoned")?.clone();
      let outcome = if let Some((name, outcome)) = pending {
        if name != request.name || outcome.path != path {
          return Err(format!(
            "A vault was already created at {}; retry with the same name and path to finish saving its configuration.",
            outcome.path.display()
          ));
        }
        outcome
      } else {
        let source = match request.source {
          WebVaultSetupSource::Local => VaultSetupSource::Local,
          WebVaultSetupSource::Clone { url } => VaultSetupSource::Clone { url },
          WebVaultSetupSource::GitHub { owner, repository } => VaultSetupSource::GitHub { owner, repository },
          WebVaultSetupSource::GitLab { namespace, repository } => VaultSetupSource::GitLab { namespace, repository },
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
        .map_err(|error| error.to_string())?;
        let outcome = WebVaultSetupOutcome {
          path: result.path,
          remote_url: result.remote_url,
        };
        *self.pending.lock().map_err(|_| "vault setup lock poisoned")? = Some((request.name.clone(), outcome.clone()));
        outcome
      };
      save_vault_config(self.config.as_deref(), &request.name, &outcome.path).map_err(|error| {
        format!("Vault was created at {}{} but its configuration could not be saved: {error}. Retry with the same name and path after fixing the error.", outcome.path.display(), outcome.remote_url.as_ref().map_or_else(String::new, |url| format!(" with remote {url}")))
      })?;
      *self.pending.lock().map_err(|_| "vault setup lock poisoned")? = None;
      let service = Arc::new(VaultService::with_config(self.root.clone(), self.config.as_deref()));
      *self.service.lock().map_err(|_| "vault service lock poisoned")? = Some(service);
      *self.setup_status.lock().map_err(|_| "vault setup lock poisoned")? = VaultSetupStatus::Configured {
        path: outcome.path.clone(),
        remote_url: outcome.remote_url.clone(),
      };
      Ok(outcome)
    })
  }

  fn status(&self) -> VaultFuture<'_, VaultStatus> {
    Box::pin(async move {
      match self.active() {
        Ok(service) => service.status().await,
        Err(error) => VaultStatus {
          phase: VaultPhase::Failed,
          ready: false,
          last_error: Some(error),
          source_commit: None,
        },
      }
    })
  }
  fn search(&self, query: String, limit: usize) -> VaultFuture<'_, StdResult<Vec<VaultSearchResult>, String>> {
    Box::pin(async move { self.active()?.search(query, limit).await })
  }
  fn read(&self, path: String) -> VaultFuture<'_, StdResult<VaultEntry, String>> {
    Box::pin(async move { self.active()?.read(path).await })
  }
  fn edit(&self, path: String) -> VaultFuture<'_, StdResult<VaultDraft, String>> {
    Box::pin(async move { self.active()?.edit(path).await })
  }
  fn save(
    &self,
    path: String,
    revision: String,
    body: String,
  ) -> VaultFuture<'_, StdResult<VaultEntry, VaultSaveError>> {
    Box::pin(async move {
      self
        .active()
        .map_err(VaultSaveError::Failure)?
        .save(path, revision, body)
        .await
    })
  }
  fn refresh(&self) -> VaultFuture<'_, StdResult<(), String>> {
    Box::pin(async move { self.active()?.refresh().await })
  }
  fn connection_command(&self) -> VaultFuture<'_, Option<String>> {
    Box::pin(async move { self.active().ok()?.connection_command().await })
  }
  fn connection_error(&self) -> VaultFuture<'_, Option<String>> {
    Box::pin(async move {
      match self.active() {
        Ok(service) => service.connection_error().await,
        Err(error) => Some(error),
      }
    })
  }
  fn verify_connection(&self) -> VaultFuture<'_, StdResult<String, String>> {
    Box::pin(async move { self.active()?.verify_connection().await })
  }
  fn connect_clients(&self) -> VaultFuture<'_, Vec<ConnectClientStatus>> {
    Box::pin(async move {
      match self.active() {
        Ok(service) => service.connect_clients().await,
        Err(_) => Vec::new(),
      }
    })
  }
  fn connect_client_action(&self, client: ConnectClient, install: bool) -> VaultFuture<'_, StdResult<String, String>> {
    Box::pin(async move { self.active()?.connect_client_action(client, install).await })
  }
  fn local_service_status(&self) -> VaultFuture<'_, LocalServiceStatus> {
    Box::pin(async move {
      match self.active() {
        Ok(service) => service.local_service_status().await,
        Err(error) => LocalServiceStatus {
          phase: LocalServicePhase::Unsupported,
          enabled: false,
          active: false,
          detail: error,
        },
      }
    })
  }
  fn local_service_action(&self, enable: bool) -> VaultFuture<'_, StdResult<String, String>> {
    Box::pin(async move { self.active()?.local_service_action(enable).await })
  }
}
