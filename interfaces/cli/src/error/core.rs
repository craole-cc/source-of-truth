//! Typed command-line argument failures.

use crate::__internal::prelude::*;

export_module!(error::core);

/// A command-line operation result.
pub type Result<T> = StdResult<T, Error>;

/// Diagnostic report returned at the application boundary.
pub type Report<T> = MietteResult<T>;

/// Invalid command-line arguments.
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

  /// The configuration option appeared more than once.
  #[error("config may only be specified once")]
  #[diagnostic(code(cli::duplicate_config), help("Supply --config once."))]
  DuplicateConfig,

  /// A path option was supplied without a value.
  #[error("{argument} requires a path")]
  #[diagnostic(code(cli::missing_path), help("Supply a path after the option."))]
  MissingPath {
    /// The option that needed a path.
    argument: String,
  },

  /// Open flags were invalid or repeated.
  #[error("invalid open arguments")]
  #[diagnostic(
    code(cli::invalid_open_arguments),
    help("Use --open [--restart] [--browser | --headless] [--tailscale].")
  )]
  InvalidOpenArguments,

  /// Browser and headless modes cannot be combined.
  #[error("--browser and --headless cannot be combined")]
  #[diagnostic(code(cli::conflicting_open_modes), help("Choose either --browser or --headless."))]
  ConflictingOpenModes,

  /// Setup received unexpected arguments.
  #[error("invalid setup arguments")]
  #[diagnostic(code(cli::invalid_setup_arguments), help("Use --setup [--seed | --no-seed]."))]
  InvalidSetupArguments,

  /// The `OpenBot` access command received an invalid action.
  #[error("invalid OpenBot access arguments")]
  #[diagnostic(
    code(cli::invalid_open_bot_arguments),
    help("Use --openbot grant or --openbot revoke.")
  )]
  InvalidOpenBotArguments,

  /// The public broker needs an explicit configuration file.
  #[error("--public-broker requires a configuration path")]
  #[diagnostic(
    code(cli::missing_public_broker_config),
    help("Supply a public broker configuration path.")
  )]
  MissingPublicBrokerConfig,

  /// The public broker command received unexpected arguments.
  #[error("invalid public broker arguments")]
  #[diagnostic(
    code(cli::invalid_public_broker_arguments),
    help("Use --public-broker <config.json>.")
  )]
  InvalidPublicBrokerArguments,

  /// Materialization requires a skill name.
  #[error("--materialize-skill requires a name")]
  #[diagnostic(code(cli::missing_skill_name), help("Supply a skill name."))]
  MissingSkillName,

  /// Materialization arguments were invalid or repeated.
  #[error("invalid skill materialization arguments")]
  #[diagnostic(
    code(cli::invalid_materialization_arguments),
    help("Use --materialize-skill <name> --launcher <path> --destination <new-directory>.")
  )]
  InvalidMaterializationArguments,

  /// Materialization requires a broker launcher.
  #[error("--materialize-skill requires --launcher")]
  #[diagnostic(code(cli::missing_launcher), help("Supply --launcher <path>."))]
  MissingLauncher,

  /// Materialization requires an output destination.
  #[error("--materialize-skill requires --destination")]
  #[diagnostic(code(cli::missing_destination), help("Supply --destination <new-directory>."))]
  MissingDestination,

  /// Owner materialization requires a skill name.
  #[error("--materialize-owner-skill requires a name")]
  #[diagnostic(code(cli::missing_owner_skill_name), help("Supply an owner skill name."))]
  MissingOwnerSkillName,

  /// Owner materialization requires an explicit internal or private visibility.
  #[error("--materialize-owner-skill requires --visibility internal|private")]
  #[diagnostic(
    code(cli::missing_owner_skill_visibility),
    help("Supply --visibility internal or --visibility private.")
  )]
  MissingOwnerSkillVisibility,

  /// The owner materialization visibility is not supported.
  #[error("owner skill visibility must be internal or private")]
  #[diagnostic(code(cli::invalid_owner_skill_visibility), help("Choose internal or private."))]
  InvalidOwnerSkillVisibility,

  /// Owner materialization requires a broker launcher.
  #[error("--materialize-owner-skill requires --launcher")]
  #[diagnostic(code(cli::missing_owner_launcher), help("Supply --launcher <path>."))]
  MissingOwnerLauncher,

  /// Owner materialization requires an output destination.
  #[error("--materialize-owner-skill requires --destination")]
  #[diagnostic(code(cli::missing_owner_destination), help("Supply --destination <new-directory>."))]
  MissingOwnerDestination,

  /// Owner materialization arguments were invalid or repeated.
  #[error("invalid owner skill materialization arguments")]
  #[diagnostic(
    code(cli::invalid_owner_materialization_arguments),
    help(
      "Use --materialize-owner-skill <name> --visibility <internal|private> --launcher <path> --destination <new-directory>."
    )
  )]
  InvalidOwnerMaterializationArguments,

  /// An unrecognized command was supplied.
  #[error("unknown option: {option}")]
  #[diagnostic(code(cli::unknown_option), help("Check the supported options."))]
  UnknownOption {
    /// The unrecognized option.
    option: String,
  },
}
