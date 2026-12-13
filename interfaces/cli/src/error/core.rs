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
  #[error("usage: --open [--restart] [--browser | --headless] [--tailscale]")]
  InvalidOpenArguments,
  /// Browser and headless modes cannot be combined.
  #[error("--browser and --headless cannot be combined")]
  ConflictingOpenModes,
  /// Setup received unexpected arguments.
  #[error("usage: --setup [--seed | --no-seed]")]
  InvalidSetupArguments,
  /// The `OpenBot` access command received an invalid action.
  #[error("usage: --openbot grant|revoke")]
  InvalidOpenBotArguments,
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
  /// Owner materialization requires a skill name.
  #[error("--materialize-owner-skill requires a name")]
  MissingOwnerSkillName,
  /// Owner materialization requires an explicit internal or private visibility.
  #[error("--materialize-owner-skill requires --visibility internal|private")]
  MissingOwnerSkillVisibility,
  /// The owner materialization visibility is not supported.
  #[error("owner skill visibility must be internal or private")]
  InvalidOwnerSkillVisibility,
  /// Owner materialization requires a broker launcher.
  #[error("--materialize-owner-skill requires --launcher")]
  MissingOwnerLauncher,
  /// Owner materialization requires an output destination.
  #[error("--materialize-owner-skill requires --destination")]
  MissingOwnerDestination,
  /// Owner materialization arguments were invalid or repeated.
  #[error(
    "usage: --materialize-owner-skill <name> --visibility <internal|private> --launcher <path> --destination <new-directory>"
  )]
  InvalidOwnerMaterializationArguments,
  /// An unrecognized command was supplied.
  #[error("unknown option: {option}")]
  UnknownOption {
    /// The unrecognized option.
    option: String,
  },
}
