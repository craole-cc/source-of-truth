#[sot_macros::prelude(prefix = "controller_error")]
pub mod definitions {
  use crate::__internal::prelude::*;

  pub type Result<T> = StdResult<T, Error>;
  pub type Report<T> = MietteResult<T>;

  #[derive(Debug, miette::Diagnostic, thiserror::Error)]
  pub enum Error {
    #[error("vault service is not configured")]
    #[diagnostic(code(controller::vault_service_unavailable), help("Set up a vault first."))]
    VaultServiceUnavailable,
    #[error("vault service lock is unavailable")]
    #[diagnostic(code(controller::vault_service_lock_poisoned), help("Restart the application."))]
    VaultServiceLockPoisoned,
    #[error("vault configuration is unavailable")]
    #[diagnostic(
      code(controller::shared_vault_configuration),
      help("Correct the vault configuration and retry.")
    )]
    SharedVaultConfiguration {
      #[source]
      #[diagnostic_source]
      source: Box<dyn Diagnostic + Send + Sync>,
    },
    #[error("invalid vault entry path: {reason}")]
    #[diagnostic(
      code(controller::invalid_entry_path),
      help("Choose a visible Markdown entry inside the vault.")
    )]
    InvalidEntryPath { reason: String },
    #[error("{operation}")]
    #[diagnostic(code(controller::entry_io), help("Check the entry and filesystem permissions."))]
    EntryIo {
      operation: &'static str,
      #[source]
      source: IOError,
    },
    #[error("{operation}")]
    #[diagnostic(
      code(controller::entry_filesystem),
      help("Check the entry and filesystem permissions.")
    )]
    EntryFilesystem {
      operation: &'static str,
      #[source]
      source: Errno,
    },
    #[error("the entry must be a regular Markdown file within the size limit")]
    #[diagnostic(
      code(controller::invalid_entry_file),
      help("Choose a regular Markdown entry within the size limit.")
    )]
    InvalidEntryFile,
    #[error("the Markdown body is too large or contains a NUL byte")]
    #[diagnostic(
      code(controller::invalid_entry_body),
      help("Reduce the body size and remove NUL bytes.")
    )]
    InvalidEntryBody,
    #[error("could not prepare a save")]
    #[diagnostic(code(controller::entry_random), help("Check operating system randomness and retry."))]
    EntryRandom {
      #[source]
      source: RandomError,
    },
    #[error("the entry could not be verified or restored after save; a file remains at {temporary}")]
    #[diagnostic(
      code(controller::entry_save_recovery),
      help("Inspect the recovery file before retrying.")
    )]
    EntrySaveRecovery {
      temporary: String,
      #[related]
      problems: Vec<Self>,
    },
    #[error("the original entry was restored after save verification failed")]
    #[diagnostic(
      code(controller::entry_verification_restored),
      help("Inspect the cause before retrying.")
    )]
    EntryVerificationRestored {
      #[source]
      #[diagnostic_source]
      source: Box<dyn Diagnostic + Send + Sync>,
    },
    #[error("could not remove temporary entry {temporary}; saved: {published}")]
    #[diagnostic(
      code(controller::entry_cleanup),
      help("Inspect the temporary entry before removing it.")
    )]
    EntryCleanup {
      temporary: String,
      published: bool,
      #[source]
      source: Errno,
    },
    #[error("save failed and temporary entry {temporary} could not be removed: {cleanup}")]
    #[diagnostic(
      code(controller::entry_cleanup_after_failure),
      help("Inspect the temporary entry before removing it.")
    )]
    EntryCleanupAfterFailure {
      temporary: String,
      cleanup: Errno,
      #[source]
      #[diagnostic_source]
      source: Box<dyn Diagnostic + Send + Sync>,
    },
    #[error("the vault edit lock is unavailable")]
    #[diagnostic(code(controller::entry_lock_poisoned), help("Restart the application and retry."))]
    EntryLockPoisoned,
    #[error("the vault save task failed")]
    #[diagnostic(
      code(controller::entry_task_failed),
      help("Inspect the underlying task failure and retry.")
    )]
    EntryTaskFailed {
      #[source]
      source: JoinError,
    },
    #[error("{operation}: {} ({added} entries added)", path.display())]
    #[diagnostic(
      code(controller::seed_io),
      help("Check the path and permissions; existing entries were not replaced.")
    )]
    SeedIo {
      operation: &'static str,
      path: PathBuf,
      added: usize,
      #[source]
      source: IOError,
    },
    #[error("{operation}: {path} ({added} entries added)")]
    #[diagnostic(
      code(controller::seed_filesystem),
      help("Inspect the path and retry; existing entries were not replaced.")
    )]
    SeedFilesystem {
      operation: &'static str,
      path: String,
      added: usize,
      #[source]
      source: Errno,
    },
    #[error("could not prepare a starter entry ({added} entries added)")]
    #[diagnostic(code(controller::seed_random), help("Check operating system randomness and retry."))]
    SeedRandom {
      added: usize,
      #[source]
      source: RandomError,
    },
    #[error("could not remove temporary starter entry {temporary} ({added} entries added)")]
    #[diagnostic(
      code(controller::seed_cleanup),
      help("Inspect the temporary entry before removing it.")
    )]
    SeedCleanup {
      temporary: String,
      added: usize,
      #[source]
      source: Errno,
    },
    #[error(
      "starter operation failed and temporary entry {temporary} could not be removed: {cleanup} ({added} entries added)"
    )]
    #[diagnostic(
      code(controller::seed_cleanup_after_error),
      help("Inspect the temporary entry before removing it.")
    )]
    SeedCleanupAfterError {
      temporary: String,
      added: usize,
      cleanup: Errno,
      #[source]
      #[diagnostic_source]
      source: Box<dyn Diagnostic + Send + Sync>,
    },
    #[error("invalid starter path: {path}")]
    #[diagnostic(code(controller::seed_invalid_path), help("Repair the embedded starter manifest."))]
    SeedInvalidPath { path: String },
    #[error("starter entry {path} has no ID")]
    #[diagnostic(code(controller::seed_missing_id), help("Repair the embedded starter manifest."))]
    SeedMissingId { path: String },
    #[error("starter entry {starter} has ID {id}, already used by {}; no entries were added", existing.display())]
    #[diagnostic(
      code(controller::seed_id_conflict),
      help("Resolve the duplicate ID before retrying.")
    )]
    SeedIdConflict {
      starter: String,
      id: String,
      existing: PathBuf,
    },
    #[error("could not make starter path relative to vault: {}", path.display())]
    #[diagnostic(code(controller::seed_relative_path), help("Check the selected vault directory."))]
    SeedRelativePath {
      path: PathBuf,
      #[source]
      source: StripPrefixError,
    },
    #[error("the private application address is not loopback")]
    #[diagnostic(
      code(controller::openbot_non_loopback),
      help("Start the application on a local address.")
    )]
    OpenbotNonLoopback,
    #[error("{operation}")]
    #[diagnostic(
      code(controller::openbot_http),
      help("Check the running application and inspect its connection status.")
    )]
    OpenbotHttp {
      operation: &'static str,
      #[source]
      source: HttpError,
    },
    #[error("the private application refused the request (HTTP {status})")]
    #[diagnostic(
      code(controller::openbot_request_refused),
      help("Check the application and its access settings.")
    )]
    OpenbotRequestRefused { status: u16 },
    #[error("the application did not confirm the OpenBot access change")]
    #[diagnostic(
      code(controller::openbot_unconfirmed),
      help("Inspect Connect an app for the current status before retrying.")
    )]
    OpenbotUnconfirmed,
    #[error("{context}")]
    Io {
      context: &'static str,
      #[source]
      source: IOError,
    },
    #[error("{context}: {}", path.display())]
    File {
      context: &'static str,
      path: PathBuf,
      #[source]
      source: IOError,
    },
    #[error(transparent)]
    #[diagnostic(transparent)]
    Configuration(#[from] ConfigurationError),
    #[error(transparent)]
    #[diagnostic(transparent)]
    Web(#[from] WebError),
    #[error("Source of Truth is already running; use --restart")]
    AlreadyRunning,
    #[error("Source of Truth is already starting or running")]
    AlreadyStarting,
    #[error("could not acquire the Source of Truth application lock")]
    ApplicationLock(#[source] IOError),
    #[error("refusing symlinked application lock")]
    SymlinkedApplicationLock,
    #[error("no available web port")]
    NoAvailableWebPort,
    #[error("could not prepare a browser launch URL")]
    MissingBrowserLaunchUrl,
    #[error("SOT_LOCAL_ADDRESS must be 127.0.0.1 in Docker mode")]
    InvalidDockerLocalAddress,
    #[error("SOT_LOCAL_PORT must be a valid non-zero port in Docker mode")]
    InvalidDockerLocalPort,
    #[error("invalid private browser session record at {}", .0.display())]
    InvalidDesktopSession(PathBuf),
    #[error("invalid vault setup: {0}")]
    InvalidVaultSetup(String),
    #[error("skill bundle could not be materialized: {0}")]
    SkillMaterialization(String),
    #[error("vault setup target already exists and is not empty: {}", .0.display())]
    VaultSetupTargetExists(PathBuf),
    #[error("{command} failed while setting up vault at {}: {detail}", path.display())]
    VaultSetupCommand {
      command: &'static str,
      path: PathBuf,
      detail: String,
    },
    #[error("{provider} repository creation failed with HTTP status {status}")]
    VaultSetupProvider { provider: &'static str, status: u16 },
    #[error("{provider} may have created repository {remote_url}, but its response could not be read (HTTP {status})")]
    VaultSetupProviderCreated {
      provider: &'static str,
      remote_url: String,
      status: u16,
    },
    #[error("{provider} created repository {remote_url}, but local setup did not finish: {detail}")]
    VaultSetupRemoteCreated {
      provider: &'static str,
      remote_url: String,
      detail: String,
    },
    #[error("set {0} to create a hosted vault repository")]
    VaultSetupMissingCredential(&'static str),
    #[error("vault setup operation failed: {detail}")]
    VaultSetupOperation { operation: &'static str, detail: String },
    #[error("could not start xdg-open for Source of Truth")]
    BrowserOpener(#[source] IOError),
    #[error("could not open Source of Truth in the browser ({0})")]
    BrowserLaunchFailed(ExitStatus),
    #[error("cannot identify {process} process")]
    CannotIdentifyProcess { process: &'static str },
    #[error("could not read notes command")]
    CannotReadNotesCommand,
    #[error("notes URL missing")]
    MissingNotesUrl,
    #[error("invalid notes URL")]
    InvalidNotesUrl,
    #[error("the running NoteDiscovery service cannot be verified for the selected vault; stop it before starting SOT")]
    ExistingNotesVaultMismatch,
    #[error("refusing symlinked notes environment file")]
    SymlinkedNotesEnvironment,
    #[error("public notes directory must not be a symlink")]
    SymlinkedPublicNotes,
    #[error("notes state must be outside the repository")]
    NotesStateInsideRepository,
    #[error("notes plugins must be outside the repository")]
    NotesPluginsInsideRepository,
    #[error("set AUTHENTICATION_PASSWORD before enabling notes authentication")]
    MissingAuthenticationPassword,
    #[error("refusing symlinked notes config")]
    SymlinkedNotesConfig,
    #[error("the unified notes service currently supports only a loopback HOST")]
    NonLoopbackHost,
    #[error("NOTEDISCOVERY_SRC is required; enter the Nix development shell or set SOT_NOTES_URL")]
    MissingNotesSource,
    #[error("NoteDiscovery source is missing {0}/")]
    NotesSourceMissing(&'static str),
    #[error("HOME is not set")]
    MissingHome,
    #[error("no free notes port between {first} and {last}")]
    NoFreeNotesPort { first: u16, last: u16 },
    #[error("notes process has no PID")]
    NotesProcessHasNoPid,
    #[error("NoteDiscovery did not start within {0} ms")]
    NotesStartupTimeout(u64),
    #[error("NoteDiscovery stopped unexpectedly: {0}")]
    NotesStopped(ExitStatus),
    #[error("could not wait for NoteDiscovery")]
    NotesWait(#[source] IOError),
    #[error("could not read {name} environment variable")]
    EnvironmentVariable {
      name: &'static str,
      #[source]
      source: VarError,
    },
    #[error("failed to stop previous web server")]
    FailedToStopLegacyWeb,
    #[error("previous web server did not stop")]
    LegacyWebDidNotStop,
    #[error("failed to stop previous notes server")]
    FailedToStopLegacyNotes,
    #[error("application did not stop")]
    ApplicationDidNotStop,
    #[error("NoteDiscovery exited during startup: {0}")]
    NotesExited(ExitStatus),
    #[error("could not signal process {pid}")]
    RunSignal {
      pid: u32,
      #[source]
      source: IOError,
    },
    #[error("failed to stop process {pid}")]
    SignalFailed { pid: u32 },
    #[error("public archive verification failed: {detail}")]
    PublicArchiveVerification { detail: String },
    #[error("could not inspect public archive verifier process status")]
    PublicArchiveWait(#[source] Errno),
    #[error("could not terminate public archive verifier process group")]
    PublicArchiveSignal(#[source] Errno),
  }

  impl Error {
    pub(crate) fn file(context: &'static str, path: &Path, source: IOError) -> Self {
      Self::File {
        context,
        path: path.to_path_buf(),
        source,
      }
    }
  }

  impl From<IOError> for Error {
    fn from(source: IOError) -> Self {
      Self::Io {
        context: "controller I/O failed",
        source,
      }
    }
  }

  /// Wraps an error with context while preserving the source error's `Display`
  /// representation. Use in `map_err` closures that return `String` so the
  /// underlying error is not discarded.
  pub fn err_ctx(context: &'static str, source: impl std::fmt::Display) -> String {
    format!("{context}: {source}")
  }
}

pub use definitions::{
  Error,
  Report,
  Result,
  err_ctx,
  prelude,
};
