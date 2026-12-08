//! Typed command-line argument failures.

use crate::__internal::prelude::*;

/// A command-line operation result.
pub type Result<T> = StdResult<T, Error>;

/// Diagnostic report returned at the application boundary.
pub type Report<T> = MietteResult<T>;

/// Invalid command-line arguments.
#[derive(Debug, miette::Diagnostic, thiserror::Error)]
pub enum Error {
  /// The configuration option appeared more than once.
  #[error("config may only be specified once")]
  DuplicateConfig,
  /// A path option was supplied without a value.
  #[error("{argument} requires a path")]
  MissingPath {
    /// The option that needed a path.
    argument: String,
  },
  /// Open flags were invalid or repeated.
  #[error("usage: --open [--restart] [--browser | --headless]")]
  InvalidOpenArguments,
  /// Browser and headless modes cannot be combined.
  #[error("--browser and --headless cannot be combined")]
  ConflictingOpenModes,
  /// Setup received unexpected arguments.
  #[error("usage: --setup")]
  InvalidSetupArguments,
  /// The public broker needs an explicit configuration file.
  #[error("--public-broker requires a configuration path")]
  MissingPublicBrokerConfig,
  /// The public broker command received unexpected arguments.
  #[error("usage: --public-broker <config.json>")]
  InvalidPublicBrokerArguments,
  /// Materialization requires a skill name.
  #[error("--materialize-skill requires a name")]
  MissingSkillName,
  /// Materialization arguments were invalid or repeated.
  #[error("usage: --materialize-skill <name> --launcher <path> --destination <new-directory>")]
  InvalidMaterializationArguments,
  /// Materialization requires a broker launcher.
  #[error("--materialize-skill requires --launcher")]
  MissingLauncher,
  /// Materialization requires an output destination.
  #[error("--materialize-skill requires --destination")]
  MissingDestination,
  /// An unrecognized command was supplied.
  #[error("unknown option: {option}")]
  UnknownOption {
    /// The unrecognized option.
    option: String,
  },
}
