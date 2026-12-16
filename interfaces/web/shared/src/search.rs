use crate::__internal::prelude::*;
export_module!(api::search);

pub type Future<'a, T> = Pin<Box<dyn StdFuture<Output = T> + Send + 'a>>;

/// Errors returned while saving a vault entry.
pub type SaveError = crate::error::Error;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum Phase {
  SettingUp,
  Ready,
  Refreshing,
  Failed,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Status {
  pub phase: Phase,
  /// Whether a previously prepared snapshot remains available.
  pub ready: bool,
  pub last_error: Option<String>,
  pub source_commit: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SearchResult {
  pub title: String,
  pub path: String,
  pub snippet: String,
  pub score: Option<f64>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Entry {
  pub title: String,
  pub path: String,
  pub content: String,
}

/// Editable Markdown body with the frontmatter and visibility fields kept out of the editor.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Draft {
  pub title: String,
  pub path: String,
  pub body: String,
  /// Opaque content revision used to reject stale writes.
  pub revision: String,
}

pub trait Search: Send + Sync {
  /// Reports vault configuration separately from indexing and search health.
  fn setup_status(&self) -> Future<'_, SetupStatus> {
    Box::pin(async {
      SetupStatus::Failed {
        detail: "Vault setup status is unavailable.".into(),
      }
    })
  }
  /// Prepares a local or remote vault and makes it the selected vault.
  fn setup(&self, _request: SetupRequest) -> Future<'_, StdResult<SetupOutcome, String>> {
    Box::pin(async { Err("Vault setup is unavailable.".into()) })
  }
  /// Set up a vault with an explicit starter-set choice or the configured default.
  fn setup_with_seed(&self, request: SetupRequest, _seed: Option<bool>) -> Future<'_, StdResult<SetupOutcome, String>> {
    self.setup(request)
  }
  /// Inventories the existing repository at `path` for adoption preview, changing nothing.
  fn adoption_preview(&self, _path: PathBuf) -> Future<'_, StdResult<SetupAdoptionPreview, String>> {
    Box::pin(async { Err("Adoption preview is unavailable.".into()) })
  }
  /// Adds the bundled public starter rules and skills to the selected vault.
  fn seed_starter(&self) -> Future<'_, StdResult<String, String>> {
    Box::pin(async { Err("Starter entries are unavailable.".into()) })
  }
  /// Validates the selected vault without changing its entries.
  fn validate(&self) -> Future<'_, StdResult<String, String>> {
    Box::pin(async { Err("Vault validation is unavailable.".into()) })
  }
  fn status(&self) -> Future<'_, Status>;
  fn search(&self, query: String, limit: usize) -> Future<'_, StdResult<Vec<SearchResult>, String>>;
  fn read(&self, path: String) -> Future<'_, StdResult<Entry, String>>;
  fn edit(&self, path: String) -> Future<'_, StdResult<Draft, String>>;
  fn save(&self, path: String, revision: String, body: String) -> Future<'_, StdResult<Entry, SaveError>>;
  /// Schedule a refresh and return immediately. Repeated calls while work is
  /// underway are coalesced into the active refresh.
  fn refresh(&self) -> Future<'_, StdResult<(), String>>;
  /// Stable owner-only stdio launcher for an app-managed MCP connection.
  fn connection_command(&self) -> Future<'_, Option<String>> {
    Box::pin(async { None })
  }
  /// Explains why the app-managed MCP launcher is unavailable, if applicable.
  fn connection_error(&self) -> Future<'_, Option<String>> {
    Box::pin(async { None })
  }
  /// Verifies the current indexed search and read tools through the active mirror.
  fn verify_connection(&self) -> Future<'_, StdResult<String, String>> {
    Box::pin(async { Err("App-managed MCP connections are unavailable.".into()) })
  }
  fn connect_clients(&self) -> Future<'_, Vec<ConnectClientStatus>> {
    Box::pin(async { Vec::new() })
  }
  fn connect_client_action(&self, _client: ConnectClient, _install: bool) -> Future<'_, StdResult<String, String>> {
    Box::pin(async { Err("Client installation is unavailable.".into()) })
  }
  fn local_service_status(&self) -> Future<'_, LocalServiceStatus> {
    Box::pin(async {
      LocalServiceStatus {
        phase: LocalServicePhase::Unsupported,
        enabled: false,
        active: false,
        detail: "Desktop autostart is unavailable on this system.".into(),
      }
    })
  }
  fn local_service_action(&self, _enable: bool) -> Future<'_, StdResult<String, String>> {
    Box::pin(async { Err("Desktop autostart is unavailable on this system.".into()) })
  }
}
