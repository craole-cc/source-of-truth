#[sot_macros::prelude(prefix = "controller_error")]
pub mod definitions {
  use crate::__internal::prelude::*;

  pub type Result<T> = StdResult<T, Error>;
  pub type Report<T> = MietteResult<T>;

  #[derive(Debug, miette::Diagnostic, thiserror::Error)]
  pub enum Error {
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
    Configuration(#[from] ConfigurationError),
    #[error(transparent)]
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
