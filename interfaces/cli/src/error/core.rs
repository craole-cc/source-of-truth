//! Typed command-line failures.

use crate::__internal::prelude::*;

export_module!(error::core);

/// A command-line operation result.
pub type Result<T> = StdResult<T, Error>;

/// Diagnostic report returned at the application boundary.
pub type Report<T> = MietteResult<T>;

/// Command-line failures other than argument parsing, which clap reports itself.
#[derive(Debug, miette::Diagnostic, thiserror::Error)]
pub enum Error {
  /// A prompt could not be written.
  #[error("could not write prompt")]
  #[diagnostic(code(cli::prompt_write), help("Check terminal output and retry."))]
  PromptWrite(#[source] IOError),

  /// A response could not be read.
  #[error("could not read response")]
  #[diagnostic(code(cli::prompt_read), help("Check terminal input and retry."))]
  PromptRead(#[source] IOError),

  /// A required response was empty.
  #[error("{label} is required")]
  #[diagnostic(code(cli::prompt_required), help("Enter a value."))]
  PromptRequired { label: String },

  /// A home directory is required.
  #[error("could not determine the home directory")]
  #[diagnostic(code(cli::missing_home), help("Set a home directory or use an absolute path."))]
  MissingHome,

  /// The current directory could not be resolved.
  #[error("could not read current directory")]
  #[diagnostic(code(cli::current_directory), help("Check the current directory and permissions."))]
  CurrentDirectory(#[source] IOError),

  /// A vault setup or configuration failure.
  #[error(transparent)]
  #[diagnostic(transparent)]
  Vault(#[from] CliVaultError),
}
