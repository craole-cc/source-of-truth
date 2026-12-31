#[allow(unused_imports)]
use crate::__internal::prelude::*;

pub use api::VaultFuture;

/// Where a new vault's files and Git history should come from.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum VaultSetupSource {
  Local,
  /// Adopt the existing Git repository at the selected path as the vault.
  ExistingRepository {
    /// Whether the caller confirmed that existing files may move into a backup folder.
    confirmed: bool,
  },
  Clone {
    url: String,
  },
  GitHub {
    owner: String,
    repository: String,
  },
  GitLab {
    namespace: String,
    repository: String,
  },
  /// Place a new local Git vault inside a Google Drive synced folder. The
  /// request path is the folder inside the synced root; Drive carries it.
  GoogleDrive,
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
  /// The folder holding files moved out of an adopted repository, when adoption moved any.
  pub backup_path: Option<PathBuf>,
  /// Counts of starter entries added and skipped, when seeding was selected.
  pub seed_summary: Option<(usize, usize)>,
}

/// Read-only inventory of what adopting an existing repository would back up.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultAdoptionPreview {
  /// The resolved absolute repository path that would be adopted.
  pub path: PathBuf,
  /// The backup folder adoption would create, when it has anything to copy.
  pub backup_path: Option<PathBuf>,
  /// Top-level entry names that would be copied, in sorted order.
  pub top_level_entries: Vec<String>,
  /// Regular files under those entries.
  pub files: u64,
  /// Directories under those entries, including the top-level ones.
  pub directories: u64,
  /// Symlinks under those entries.
  pub symlinks: u64,
  /// Total size of the regular files, in bytes.
  pub bytes: u64,
}

/// Whether the local app has a configured vault, independently of index health.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum VaultSetupStatus {
  NotConfigured,
  Configured { path: PathBuf, remote_url: Option<String> },
  Failed { detail: String },
}

/// Choices handed to the local app before its wizard opens.
///
/// For example by the website's create-your-vault deep link or installer.
/// Every field is optional; anything absent keeps the wizard's empty default.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultSetupPrefill {
  pub name: Option<String>,
  pub path: Option<String>,
  /// Wizard source value: `local`, `existing`, `clone`, `github`, `gitlab`, or `drive`.
  pub source: Option<String>,
  /// Wizard seed value: `auto`, `yes`, or `no`.
  pub seed: Option<String>,
  pub url: Option<String>,
  pub owner: Option<String>,
  pub namespace: Option<String>,
  pub repository: Option<String>,
}

impl VaultSetupPrefill {
  pub const EMPTY: Self = Self {
    name: None,
    path: None,
    source: None,
    seed: None,
    url: None,
    owner: None,
    namespace: None,
    repository: None,
  };
}

/// Phase of the local app's vault sync (commit, then push when a remote is set).
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum VaultSyncPhase {
  NotConfigured,
  Synced,
  LocalOnly,
  Pending,
  Conflict,
  Failed,
}

/// Last sync state reported to the vault pages.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultSyncStatus {
  pub phase: VaultSyncPhase,
  /// The `origin` URL, or the synced folder path for a Google Drive vault.
  pub destination: Option<String>,
  pub detail: String,
  /// Unix seconds of the last attempt, when one has run.
  pub last_attempt_unix_seconds: Option<u64>,
}

/// Result of one explicit sync pass.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultSyncOutcome {
  pub phase: VaultSyncPhase,
  pub committed: bool,
  pub pushed: bool,
  pub destination: Option<String>,
  pub detail: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConnectClient {
  OpenBot,
  Codex,
  Pi,
  Hermes,
  Copilot,
  Vscode,
}

impl ConnectClient {
  #[must_use]
  pub const fn id(self) -> &'static str {
    match self {
      Self::OpenBot => "openbot",
      Self::Codex => "codex",
      Self::Pi => "pi",
      Self::Hermes => "hermes",
      Self::Copilot => "copilot",
      Self::Vscode => "vscode",
    }
  }

  #[must_use]
  pub fn from_id(value: &str) -> Option<Self> {
    match value {
      "openbot" => Some(Self::OpenBot),
      "codex" => Some(Self::Codex),
      "pi" => Some(Self::Pi),
      "hermes" => Some(Self::Hermes),
      "copilot" => Some(Self::Copilot),
      "vscode" => Some(Self::Vscode),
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
  fn setup(&self, _request: VaultSetupRequest) -> VaultFuture<'_, StdResult<VaultSetupOutcome, String>> {
    Box::pin(async { Err("Vault setup is unavailable.".into()) })
  }
  /// Set up a vault with an explicit starter-set choice or the configured default.
  fn setup_with_seed(
    &self,
    request: VaultSetupRequest,
    _seed: Option<bool>,
  ) -> VaultFuture<'_, StdResult<VaultSetupOutcome, String>> {
    self.setup(request)
  }
  /// Returns choices handed to this app before the wizard opened, if any.
  fn setup_prefill(&self) -> VaultFuture<'_, VaultSetupPrefill> {
    Box::pin(async { VaultSetupPrefill::EMPTY })
  }
  /// Reports the last vault sync state without starting a new pass.
  fn sync_status(&self) -> VaultFuture<'_, VaultSyncStatus> {
    Box::pin(async {
      VaultSyncStatus {
        phase: VaultSyncPhase::NotConfigured,
        destination: None,
        detail: "Vault sync is unavailable in this session.".into(),
        last_attempt_unix_seconds: None,
      }
    })
  }
  /// Commits pending vault changes and pushes when a Git remote is configured.
  fn sync_now(&self) -> VaultFuture<'_, StdResult<VaultSyncOutcome, String>> {
    Box::pin(async { Err("Vault sync is unavailable in this session.".into()) })
  }
  /// Inventories the existing repository at `path` for adoption preview, changing nothing.
  fn adoption_preview(&self, _path: PathBuf) -> VaultFuture<'_, StdResult<VaultAdoptionPreview, String>> {
    Box::pin(async { Err("Adoption preview is unavailable.".into()) })
  }
  /// Adds the bundled starter rules, skills, and internal help docs to the selected vault.
  fn seed_starter(&self) -> VaultFuture<'_, StdResult<String, String>> {
    Box::pin(async { Err("Starter entries are unavailable.".into()) })
  }
  /// Validates the selected vault without changing its entries.
  fn validate(&self) -> VaultFuture<'_, StdResult<String, String>> {
    Box::pin(async { Err("Vault validation is unavailable.".into()) })
  }
  /// Stable owner-only stdio launcher for an app-managed MCP connection.
  fn connection_command(&self) -> VaultFuture<'_, Option<String>> {
    Box::pin(async { None })
  }
  /// Explains why the app-managed MCP launcher is unavailable, if applicable.
  fn connection_error(&self) -> VaultFuture<'_, Option<String>> {
    Box::pin(async { None })
  }
  /// Verifies the current indexed search and read tools through the active mirror.
  fn verify_connection(&self) -> VaultFuture<'_, StdResult<String, String>> {
    Box::pin(async { Err("App-managed MCP connections are unavailable.".into()) })
  }
  fn connect_clients(&self) -> VaultFuture<'_, Vec<ConnectClientStatus>> {
    Box::pin(async { Vec::new() })
  }
  fn connect_client_action(
    &self,
    _client: ConnectClient,
    _install: bool,
  ) -> VaultFuture<'_, StdResult<String, String>> {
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
  fn local_service_action(&self, _enable: bool) -> VaultFuture<'_, StdResult<String, String>> {
    Box::pin(async { Err("Desktop autostart is unavailable on this system.".into()) })
  }
}
