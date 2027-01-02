#[allow(unused_imports)]
use crate::__internal::prelude::*;

pub use api::VaultFuture;
use api::{
  Role,
  Visibility,
  grants::{
    Access,
    GrantTarget,
  },
};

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

/// One §8 agent proposal as the owner review page shows it: who
/// submitted what, against which base, and how it was decided.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ProposalOverview {
  pub id: String,
  pub agent_name: String,
  pub agent_id: String,
  /// `create` or `edit` (the stored operation label).
  pub operation: String,
  pub target_path: String,
  pub visibility: Visibility,
  pub area: String,
  /// `pending`, `approved`, `rejected`, or `expired`.
  pub status: String,
  pub created: u64,
  pub decided_at: Option<u64>,
  pub decision_commit: Option<String>,
  pub session_label: Option<String>,
  pub task_label: Option<String>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LocalServiceStatus {
  pub phase: LocalServicePhase,
  pub enabled: bool,
  pub active: bool,
  pub detail: String,
}

/// A freshly created collaborator invite (§5.2). `opaque` is shown
/// exactly once, inside the redeem link the owner sends.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CreatedInvite {
  /// Public id of the invite.
  pub id: String,
  /// The opaque credential: `v1.<id>.<secret>`.
  pub opaque: String,
  /// Role the redeemer receives (§5.1).
  pub role: Role,
  /// Unix seconds after which the invite stops redeeming; `None` never.
  pub expires_at: Option<u64>,
}

/// One invite as the sharing page and the redeem landing preview see it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct InviteSummary {
  /// Public id of the invite.
  pub id: String,
  /// Optional human label ("Alex").
  pub label: Option<String>,
  /// Role the redeemer receives (§5.1).
  pub role: Role,
  /// Unix seconds of creation.
  pub created: u64,
  /// Unix seconds after which the invite stops redeeming; `None` never.
  pub expires_at: Option<u64>,
  /// Unix seconds of the single successful redemption, if any.
  pub redeemed_at: Option<u64>,
  /// Session ids bound at redemption (killed on revoke).
  pub session_ids: Vec<String>,
  /// Tool token minted at redemption (revoked on revoke).
  pub token_id: Option<String>,
  /// Sign-in email registered at redemption, if the collaborator
  /// set one (§6).
  pub email: Option<String>,
}

/// What a successful redemption hands the collaborator: the session
/// cookie value to set and the tool token to show exactly once.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct RedeemedInvite {
  /// Cookie value for the collaborator session (§5.2).
  pub session_cookie: String,
  /// Fresh §4.1 bearer token carrying the invite role's scopes.
  pub token_opaque: String,
  /// Role the session and token carry (§5.1).
  pub role: Role,
  /// Invite label, for the welcome message.
  pub label: Option<String>,
  /// Sign-in email the collaborator registered, when one was set
  /// (§6); `None` for a bare link redemption.
  pub email: Option<String>,
}

/// What a successful email + password sign-in hands the
/// collaborator: a fresh session cookie (§5.2, §6). No tool token is
/// minted — the redemption token stays the only one.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SignedInInvite {
  /// Cookie value for the fresh collaborator session (§5.2).
  pub session_cookie: String,
  /// Normalized sign-in email (§6).
  pub email: String,
  /// Role the session carries (§5.1).
  pub role: Role,
  /// Invite label, for the welcome message.
  pub label: Option<String>,
}

/// One live collaborator session (§5.2).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct CollaboratorSession {
  /// Public id of the session.
  pub id: String,
  /// Invite whose redemption created this session.
  pub invite_id: String,
  /// Role the session carries (§5.1).
  pub role: Role,
  /// Unix seconds of creation.
  pub created: u64,
  /// Unix seconds of the last successful resolution, if any.
  pub last_used: Option<u64>,
}

/// One per-entry/per-visibility grant (§6) as the sharing surfaces
/// see it. Exactly one of `entry` / `visibility` is set.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct GrantSummary {
  /// Public id of the grant.
  pub id: String,
  /// Invite id the grant acts under (§5.2 subject).
  pub subject: String,
  /// Entry id when the grant targets one entry.
  pub entry: Option<String>,
  /// Visibility band when the grant targets a whole band.
  pub visibility: Option<Visibility>,
  /// Reach of the grant (write includes read).
  pub access: Access,
  /// Unix seconds of creation.
  pub created: u64,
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
  /// Creates a collaborator invite (§5.2). The returned opaque makes
  /// the single-use redeem link; it is shown exactly once.
  fn invite_create(
    &self,
    _label: Option<String>,
    _role: Role,
    _expires_at: Option<u64>,
  ) -> VaultFuture<'_, StdResult<CreatedInvite, String>> {
    Box::pin(async { Err("Invites are unavailable.".into()) })
  }
  /// Previews a live invite without redeeming it (the landing page):
  /// `Some` only for an unexpired, unredeemed invite with a matching
  /// secret.
  fn invite_preview(&self, _opaque: &str) -> VaultFuture<'_, Option<InviteSummary>> {
    Box::pin(async { None })
  }
  /// Redeems an invite exactly once: stamps it used, binds a fresh
  /// session plus a role-scoped tool token, and returns both
  /// credentials (the token is shown to the collaborator exactly once).
  /// When `email` and `password` are both given (§6), they are
  /// validated before the link is burned and registered as the
  /// collaborator's sign-in credentials; both or neither, never one.
  fn invite_redeem(
    &self,
    _opaque: &str,
    _email: Option<String>,
    _password: Option<String>,
  ) -> VaultFuture<'_, StdResult<RedeemedInvite, String>> {
    Box::pin(async { Err("Invites are unavailable.".into()) })
  }
  /// Signs a collaborator in with the email + password registered at
  /// redemption (§6): verifies the password and binds a fresh
  /// session under the invite — no new tool token. Every failure is
  /// the same refusal, so sign-in cannot enumerate accounts.
  fn collaborator_sign_in(
    &self,
    _email: String,
    _password: String,
  ) -> VaultFuture<'_, StdResult<SignedInInvite, String>> {
    Box::pin(async { Err("Sign-in is unavailable.".into()) })
  }
  /// Lists invites with the sessions and token they bound.
  fn invites(&self) -> VaultFuture<'_, Vec<InviteSummary>> {
    Box::pin(async { Vec::new() })
  }
  /// Revokes an invite and everything it bound (sessions + token).
  fn invite_revoke(&self, _id: &str) -> VaultFuture<'_, StdResult<bool, String>> {
    Box::pin(async { Err("Invites are unavailable.".into()) })
  }
  /// Lists live collaborator sessions.
  fn collaborator_sessions(&self) -> VaultFuture<'_, Vec<CollaboratorSession>> {
    Box::pin(async { Vec::new() })
  }
  /// Revokes one collaborator session.
  fn revoke_collaborator_session(&self, _id: &str) -> VaultFuture<'_, StdResult<bool, String>> {
    Box::pin(async { Err("Invites are unavailable.".into()) })
  }
  /// Grants one invite subject access (§6): to a single entry or a
  /// whole visibility band, read or write. Idempotent per triple.
  fn grant_create(
    &self,
    _subject: String,
    _target: GrantTarget,
    _access: Access,
  ) -> VaultFuture<'_, StdResult<GrantSummary, String>> {
    Box::pin(async { Err("Grants are unavailable.".into()) })
  }
  /// Lists every stored grant.
  fn grants(&self) -> VaultFuture<'_, Vec<GrantSummary>> {
    Box::pin(async { Vec::new() })
  }
  /// Revokes one grant.
  fn grant_revoke(&self, _id: &str) -> VaultFuture<'_, StdResult<bool, String>> {
    Box::pin(async { Err("Grants are unavailable.".into()) })
  }
  /// Lists §8 agent proposals for the owner review page, newest
  /// decision-relevant state included; empty when unavailable.
  fn proposals(&self) -> VaultFuture<'_, Vec<ProposalOverview>> {
    Box::pin(async { Vec::new() })
  }
  /// The unified diff of one pending proposal against its base
  /// commit; decided proposals have no diff to review.
  fn proposal_diff(&self, _id: &str) -> VaultFuture<'_, StdResult<String, String>> {
    Box::pin(async { Err("Proposal review is unavailable.".into()) })
  }
  /// Approves one pending proposal: the blob-rechecked cherry-pick
  /// lands it on the canonical branch as an agent-authored commit.
  fn proposal_approve(&self, _id: &str) -> VaultFuture<'_, StdResult<ProposalOverview, String>> {
    Box::pin(async { Err("Proposal review is unavailable.".into()) })
  }
  /// Rejects one pending proposal, discarding its prepared branch
  /// and worktree; the canonical vault is untouched.
  fn proposal_reject(&self, _id: &str) -> VaultFuture<'_, StdResult<ProposalOverview, String>> {
    Box::pin(async { Err("Proposal review is unavailable.".into()) })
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
