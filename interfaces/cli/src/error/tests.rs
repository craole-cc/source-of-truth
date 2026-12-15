use crate::__internal::prelude::*;

#[test]
fn internal_prelude_preserves_error_types() {
  use super::__internal::prelude::*;

  let _: Option<Error> = None;
  let _: Option<VaultError> = None;
  let _: Option<super::vault::__internal::prelude::VaultError> = None::<super::vault::Error>;
  let _: Option<super::vault::prelude::CliVaultError> = None::<super::vault::Error>;
}

#[test]
fn incomplete_configuration_save_keeps_its_cause_and_code() {
  let error = Error::vault_config_save_incomplete(
    PathBuf::from("/synthetic/vault"),
    Some("https://example.invalid/vault".into()),
    Box::new(sot_controller::error::Error::MissingHome),
  );
  assert_eq!(
    Diagnostic::code(&error).unwrap().to_string(),
    "cli::vault_config_save_incomplete"
  );
  assert!(Diagnostic::diagnostic_source(&error).is_some());
  assert!(std::error::Error::source(&error).is_some());
}

#[test]
fn configuration_retry_failure_keeps_related_error_and_code() {
  let error = Error::vault_config_retry_failed(
    PathBuf::from("/synthetic/vault"),
    None,
    Box::new(sot_controller::error::Error::MissingHome),
    Error::MissingHome,
  );
  assert_eq!(
    Diagnostic::code(&error).unwrap().to_string(),
    "cli::vault_config_retry_failed"
  );
  assert!(Diagnostic::diagnostic_source(&error).is_some());
  assert!(std::error::Error::source(&error).is_some());
  assert_eq!(Diagnostic::related(&error).unwrap().count(), 1);
}
