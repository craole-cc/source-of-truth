#[sot_macros::prelude(prefix = "error")]
pub mod error {
  use crate::__internal::prelude::*;

  /// Result type for configuration lookups.
  pub type Result<T> = StdResult<T, Error>;

  /// Miette report type for application entry points.
  pub type Report<T> = MietteResult<T>;

  /// Errors returned while resolving configuration values.
  #[derive(Debug, miette::Diagnostic, thiserror::Error)]
  pub enum Error {
    /// The vault configuration is invalid or the vault cannot be located.
    #[error("{0}")]
    Vault(String),

    /// The selected vault directory could not be canonicalized.
    #[error("The vault directory does not exist: {}", .path.display())]
    CanonicalizeVaultDirectory {
      /// The selected directory.
      path: PathBuf,
      /// The operating-system error.
      #[source]
      source: IOError,
    },

    /// The Git command could not be started for the selected vault.
    #[error("could not run git in the vault directory {}", .directory.display())]
    StartGit {
      /// The directory from which Git would have been run.
      directory: PathBuf,
      /// The process-start error.
      #[source]
      source: IOError,
    },

    /// Git returned a repository path that was not valid UTF-8.
    #[error("git returned a repository path that was not valid UTF-8")]
    InvalidGitRepositoryPath(#[source] Utf8Error),

    /// The Git repository path returned by Git could not be canonicalized.
    #[error("could not resolve git repository path {}", .path.display())]
    CanonicalizeGitRepository {
      /// The repository path returned by Git.
      path: PathBuf,
      /// The operating-system error.
      #[source]
      source: IOError,
    },

    /// The vault path could not be made relative to the selected Git repository.
    #[error(
      "the vault directory {} is not inside git repository {}",
      .vault.display(),
      .repository.display()
    )]
    VaultOutsideGitRepository {
      /// The canonical vault directory.
      vault: PathBuf,
      /// The canonical Git repository directory.
      repository: PathBuf,
      /// The path-prefix error.
      #[source]
      source: StripPrefixError,
    },

    /// The workspace root could not be resolved.
    #[error("could not resolve workspace root")]
    ResolveWorkspaceRoot(#[source] IOError),

    /// The configured server port is not a valid unsigned 16-bit integer.
    #[error("server port must be a valid port number")]
    InvalidServerPort(#[source] ParseIntError),

    /// The workspace manifest could not be read.
    #[error("could not read workspace manifest")]
    ReadWorkspaceManifest(#[source] IOError),

    /// The workspace manifest is not valid TOML.
    #[error("could not parse workspace manifest")]
    ParseWorkspaceManifest(#[source] TomlError),

    /// Required workspace metadata is missing.
    #[error("workspace metadata is missing: {0}")]
    MissingWorkspaceMetadata(&'static str),

    /// A toolchain command or output could not be processed.
    #[error("{0}")]
    Toolchain(String),

    /// The Rust compiler could not be started.
    #[error("could not run rustc")]
    RunRustc(#[source] IOError),

    /// The sysroot output was not valid UTF-8.
    #[error("rustc returned a non-UTF-8 sysroot")]
    InvalidSysroot(#[source] FromUtf8Error),

    /// The installed toolchain manifest could not be read or parsed.
    #[error("could not read installed toolchain manifest")]
    ReadInstalledManifest(#[source] IOError),

    #[error("could not parse installed toolchain manifest")]
    ParseInstalledManifest(#[source] TomlError),
  }
}
