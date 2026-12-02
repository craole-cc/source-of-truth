use std::{
  future::Future,
  path::PathBuf,
  pin::Pin,
};

pub type VaultFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum VaultPhase {
  SettingUp,
  Ready,
  Refreshing,
  Failed,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultStatus {
  pub phase: VaultPhase,
  /// Whether a previously prepared snapshot remains available.
  pub ready: bool,
  pub last_error: Option<String>,
  pub source_commit: Option<String>,
}

/// Where a new vault's files and Git history should come from.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum VaultSetupSource {
  Local,
  Clone { url: String },
  GitHub { owner: String, repository: String },
  GitLab { namespace: String, repository: String },
}

/// User-entered details for selecting or creating a vault.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultSetupRequest {
  pub name: String,
  pub path: PathBuf,
  pub source: VaultSetupSource,
}

/// Result of preparing a vault and saving it as the selected configuration.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultSetupOutcome {
  pub path: PathBuf,
  pub remote_url: Option<String>,
}

/// Whether the local app has a configured vault, independently of index health.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum VaultSetupStatus {
  NotConfigured,
  Configured { path: PathBuf, remote_url: Option<String> },
  Failed { detail: String },
}

#[derive(Clone, Debug, PartialEq)]
pub struct VaultSearchResult {
  pub title: String,
  pub path: String,
  pub snippet: String,
  pub score: Option<f64>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultEntry {
  pub title: String,
  pub path: String,
  pub content: String,
}

/// Editable Markdown body with the frontmatter and visibility fields kept out of the editor.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultDraft {
  pub title: String,
  pub path: String,
  pub body: String,
  /// Opaque content revision used to reject stale writes.
  pub revision: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConnectClient {
  Codex,
  Pi,
  Hermes,
  Copilot,
}

impl ConnectClient {
  #[must_use]
  pub const fn id(self) -> &'static str {
    match self {
      Self::Codex => "codex",
      Self::Pi => "pi",
      Self::Hermes => "hermes",
      Self::Copilot => "copilot",
    }
  }

  #[must_use]
  pub fn from_id(value: &str) -> Option<Self> {
    match value {
      "codex" => Some(Self::Codex),
      "pi" => Some(Self::Pi),
      "hermes" => Some(Self::Hermes),
      "copilot" => Some(Self::Copilot),
      _ => None,
    }
  }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConnectClientPhase {
  Ready,
  Installed,
  Conflict,
  Unavailable,
  InvalidConfig,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConnectClientStatus {
  pub client: ConnectClient,
  pub phase: ConnectClientPhase,
  pub entry_name: Option<String>,
  /// Whether the controls may remove the matching user-level entry.
  pub removable: bool,
  /// Whether Home Manager owns the Hermes configuration file.
  pub managed: bool,
  pub detail: String,
  pub config_path: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LocalServicePhase {
  Unsupported,
  Disabled,
  Enabled,
  Active,
  Failed,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LocalServiceStatus {
  pub phase: LocalServicePhase,
  pub enabled: bool,
  pub active: bool,
  pub detail: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum VaultSaveError {
  Conflict,
  Failure(String),
}

pub trait VaultSearch: Send + Sync {
  /// Reports vault configuration separately from indexing and search health.
  fn setup_status(&self) -> VaultFuture<'_, VaultSetupStatus> {
    Box::pin(async {
      VaultSetupStatus::Failed {
        detail: "Vault setup status is unavailable.".into(),
      }
    })
  }
  /// Prepares a local or remote vault and makes it the selected vault.
  fn setup(&self, _request: VaultSetupRequest) -> VaultFuture<'_, Result<VaultSetupOutcome, String>> {
    Box::pin(async { Err("Vault setup is unavailable.".into()) })
  }
  fn status(&self) -> VaultFuture<'_, VaultStatus>;
  fn search(&self, query: String, limit: usize) -> VaultFuture<'_, Result<Vec<VaultSearchResult>, String>>;
  fn read(&self, path: String) -> VaultFuture<'_, Result<VaultEntry, String>>;
  fn edit(&self, path: String) -> VaultFuture<'_, Result<VaultDraft, String>>;
  fn save(&self, path: String, revision: String, body: String) -> VaultFuture<'_, Result<VaultEntry, VaultSaveError>>;
  /// Schedule a refresh and return immediately. Repeated calls while work is
  /// underway are coalesced into the active refresh.
  fn refresh(&self) -> VaultFuture<'_, Result<(), String>>;
  /// Stable owner-only stdio launcher for an app-managed MCP connection.
  fn connection_command(&self) -> VaultFuture<'_, Option<String>> {
    Box::pin(async { None })
  }
  /// Explains why the app-managed MCP launcher is unavailable, if applicable.
  fn connection_error(&self) -> VaultFuture<'_, Option<String>> {
    Box::pin(async { None })
  }
  /// Verifies the current indexed search and read tools through the active mirror.
  fn verify_connection(&self) -> VaultFuture<'_, Result<String, String>> {
    Box::pin(async { Err("App-managed MCP connections are unavailable.".into()) })
  }
  fn connect_clients(&self) -> VaultFuture<'_, Vec<ConnectClientStatus>> {
    Box::pin(async { Vec::new() })
  }
  fn connect_client_action(&self, _client: ConnectClient, _install: bool) -> VaultFuture<'_, Result<String, String>> {
    Box::pin(async { Err("Client installation is unavailable.".into()) })
  }
  fn local_service_status(&self) -> VaultFuture<'_, LocalServiceStatus> {
    Box::pin(async {
      LocalServiceStatus {
        phase: LocalServicePhase::Unsupported,
        enabled: false,
        active: false,
        detail: "Desktop autostart is unavailable on this system.".into(),
      }
    })
  }
  fn local_service_action(&self, _enable: bool) -> VaultFuture<'_, Result<String, String>> {
    Box::pin(async { Err("Desktop autostart is unavailable on this system.".into()) })
  }
}
