//! Errors and result types for the command-line interface.

mod core;
pub(crate) mod vault;

#[cfg(test)]
mod tests;

pub use self::core::{
  Error,
  Report,
  Result,
};

/// Contextual aliases shared within the crate.
pub(crate) mod prelude {
  pub use super::{
    core::{
      Error as CliError,
      Report as CliReport,
      Result as CliResult,
    },
    vault::Error as CliVaultError,
  };
}

/// Internal aliases used by the error module's tests.
pub(crate) mod __internal {
  /// Vault error under its plain module name.
  pub mod prelude {
    #[allow(unused_imports)]
    pub use super::super::vault::Error as VaultError;
  }
}
