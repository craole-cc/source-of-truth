use {
  miette::Diagnostic,
  sot_cli::{
    CliError,
    error::vault::Error as VaultError,
  },
  std::path::PathBuf,
};

#[test]
fn vault_error_constructor_preserves_public_matching_and_diagnostics() {
  let error = CliError::vault_config_save_incomplete(
    PathBuf::from("/synthetic/vault"),
    None,
    Box::new(sot_controller::error::Error::MissingHome),
  );
  assert_eq!(
    Diagnostic::code(&error).unwrap().to_string(),
    "cli::vault_config_save_incomplete"
  );
  assert!(std::error::Error::source(&error).is_some());
  assert!(matches!(error, CliError::Vault(VaultError::SaveIncomplete { .. })));
}

#[test]
fn vault_errors_convert_to_the_cli_error() {
  let vault_error = VaultError::SaveIncomplete {
    path: PathBuf::from("/synthetic/vault"),
    remote_url: None,
    source: Box::new(sot_controller::error::Error::MissingHome),
  };
  let error: CliError = vault_error.into();
  assert!(matches!(error, CliError::Vault(VaultError::SaveIncomplete { .. })));
}

#[test]
fn grouped_error_is_available_through_preludes_and_module_paths() {
  let _: Option<sot_cli::error::VaultError> = None::<sot_cli::error::vault::Error>;
  let _: Option<sot_cli::error::vault::prelude::CliVaultError> = None::<sot_cli::error::VaultError>;
  let _: Option<sot_cli::error::prelude::CliVaultError> = None::<sot_cli::prelude::CliVaultError>;
  let _: Option<sot_cli::CliVaultError> = None::<sot_cli::error::VaultError>;
  let _: Option<sot_cli::CliError> = None::<sot_cli::error::Error>;
  let _: Option<sot_cli::CliResult<()>> = None::<sot_cli::error::Result<()>>;
  let _: Option<sot_cli::CliReport<()>> = None::<sot_cli::error::Report<()>>;
}
