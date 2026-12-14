//! Errors and result types for the command-line interface.

mod core;
pub mod vault;

#[cfg(test)]
mod tests;

pub(crate) mod __internal {
  pub mod prelude {
    pub use super::super::{
      core::{
        Error,
        Report,
        Result,
      },
      vault::VaultError,
    };
  }
}

/// Contextual error exports for CLI consumers.
pub mod prelude {
  pub use super::__internal::prelude::{
    Error as CliError,
    Report as CliReport,
    Result as CliResult,
    VaultError as CliVaultError,
  };
}

pub use self::__internal::prelude::{
  Error,
  Report,
  Result,
  VaultError,
};
