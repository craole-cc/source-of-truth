//! Vault configuration failures and their constructors.

use crate::__internal::prelude::*;

/// Contextual alias for the vault error type.
pub mod prelude {
  #[allow(unused_imports)]
  pub use super::Error as CliVaultError;
}

/// Internal alias used by the error module's tests.
pub mod __internal {
  /// Vault error under its plain module name.
  pub mod prelude {
    #[allow(unused_imports)]
    pub use super::super::Error as VaultError;
  }
}

/// Failures after a vault repository has been created.
#[derive(Debug, miette::Diagnostic, thiserror::Error)]
pub enum Error {
  /// Repository setup succeeded, but its configuration could not be saved.
  #[error("repository setup succeeded at {}, but configuration was not saved; remote: {}", .path.display(), .remote_url.as_deref().unwrap_or("none"))]
  #[diagnostic(
    code(cli::vault_config_save_incomplete),
    help("Save the configuration again without recreating the repository.")
  )]
  SaveIncomplete {
    /// The existing repository path.
    path: PathBuf,
    /// The remote created during setup, when applicable.
    remote_url: Option<String>,
    /// The configuration-save failure.
    #[source]
    #[diagnostic_source]
    source: Box<dyn Diagnostic + Send + Sync>,
  },
  /// Retrying the configuration save failed before a new save could start.
  #[error("repository setup succeeded at {}, but configuration was not saved", .path.display())]
  #[diagnostic(
    code(cli::vault_config_retry_failed),
    help("Save the configuration without recreating the repository.")
  )]
  RetryFailed {
    /// The existing repository path.
    path: PathBuf,
    /// The remote created during setup, when applicable.
    remote_url: Option<String>,
    /// The original configuration-save failure.
    #[source]
    #[diagnostic_source]
    source: Box<dyn Diagnostic + Send + Sync>,
    /// The failure that stopped the retry.
    #[related]
    retry: Vec<CliError>,
  },
}

impl CliError {
  /// Record a successful repository setup whose configuration could not be saved.
  #[must_use]
  pub fn vault_config_save_incomplete(
    path: PathBuf,
    remote_url: Option<String>,
    source: Box<dyn Diagnostic + Send + Sync>,
  ) -> Self {
    Error::SaveIncomplete {
      path,
      remote_url,
      source,
    }
    .into()
  }

  /// Record a failure that prevented retrying a configuration save.
  #[must_use]
  pub fn vault_config_retry_failed(
    path: PathBuf,
    remote_url: Option<String>,
    source: Box<dyn Diagnostic + Send + Sync>,
    retry: Self,
  ) -> Self {
    Error::RetryFailed {
      path,
      remote_url,
      source,
      retry: vec![retry],
    }
    .into()
  }
}
