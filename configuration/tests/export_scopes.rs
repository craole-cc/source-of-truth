use std::path::{Path, PathBuf};

#[test]
fn resolved_values_follow_the_module_hierarchy() {
  // Constants
  assert_eq!(configuration::resolved::STYLES_DIR, configuration::STYLES_DIR);
  assert_eq!(
    configuration::resolved::__internal::prelude::STYLES_DIR,
    configuration::STYLES_DIR
  );
  assert_eq!(
    configuration::resolved::__internal::prelude::CONFIGURATION_STYLES_DIR,
    configuration::STYLES_DIR
  );
  assert_eq!(configuration::resolved::prelude::STYLES_DIR, configuration::STYLES_DIR);
  assert_eq!(
    configuration::__internal::prelude::STYLES_DIR,
    configuration::STYLES_DIR
  );
  assert_eq!(
    configuration::__internal::prelude::CONFIGURATION_STYLES_DIR,
    configuration::STYLES_DIR
  );
  assert_eq!(
    configuration::prelude::CONFIGURATION_STYLES_DIR,
    configuration::STYLES_DIR
  );
  assert_eq!(configuration::CONFIGURATION_STYLES_DIR, configuration::STYLES_DIR);
  assert_eq!(
    configuration::resolved::prelude::TAILWIND_STYLESHEET,
    configuration::TAILWIND_STYLESHEET
  );
  assert_eq!(
    configuration::prelude::CONFIGURATION_TAILWIND_STYLESHEET,
    configuration::TAILWIND_STYLESHEET
  );

  // Functions
  let _: fn() -> configuration::Result<u16> = configuration::resolved::server_port;
  let _: fn() -> configuration::Result<u16> = configuration::resolved::__internal::prelude::server_port;
  let _: fn() -> configuration::Result<u16> = configuration::resolved::__internal::prelude::configuration_server_port;
  let _: fn() -> configuration::Result<u16> = configuration::resolved::prelude::server_port;
  let _: fn() -> configuration::Result<u16> = configuration::__internal::prelude::server_port;
  let _: fn() -> configuration::Result<u16> = configuration::__internal::prelude::configuration_server_port;
  let _: fn() -> configuration::Result<u16> = configuration::prelude::configuration_server_port;
  let _: fn() -> configuration::Result<u16> = configuration::configuration_server_port;
  let _: fn() -> configuration::Result<u16> = configuration::server_port;

  let _: fn() -> bool = configuration::resolved::server_port_pinned;
  let _: fn() -> bool = configuration::resolved::prelude::server_port_pinned;
  let _: fn() -> bool = configuration::__internal::prelude::server_port_pinned;
  let _: fn() -> bool = configuration::prelude::configuration_server_port_pinned;
  let _: fn() -> bool = configuration::server_port_pinned;

  let _: fn() -> configuration::Result<std::ops::RangeInclusive<u16>> = configuration::resolved::server_ports;
  let _: fn() -> configuration::Result<std::ops::RangeInclusive<u16>> = configuration::server_ports;

  let _: fn() -> configuration::Result<PathBuf> = configuration::resolved::workspace_root;
  let _: fn() -> configuration::Result<PathBuf> = configuration::prelude::configuration_workspace_root;
  let _: fn() -> configuration::Result<PathBuf> = configuration::workspace_root;

  let _: fn(&Path) -> PathBuf = configuration::resolved::runtime_dir;
  let _: fn(&Path) -> PathBuf = configuration::runtime_dir;
  let _: fn(&Path) -> PathBuf = configuration::resolved::public_notes_dir;
  let _: fn(&Path) -> PathBuf = configuration::public_notes_dir;

  // env_key
  let _: fn(&str) -> String = configuration::resolved::env_key;
  let _: fn(&str) -> String = configuration::resolved::__internal::prelude::env_key;
  let _: fn(&str) -> String = configuration::resolved::__internal::prelude::configuration_env_key;
  let _: fn(&str) -> String = configuration::resolved::prelude::env_key;
  let _: fn(&str) -> String = configuration::__internal::prelude::env_key;
  let _: fn(&str) -> String = configuration::__internal::prelude::configuration_env_key;
  let _: fn(&str) -> String = configuration::prelude::configuration_env_key;
  let _: fn(&str) -> String = configuration::configuration_env_key;
  let _: fn(&str) -> String = configuration::env_key;
}

#[test]
fn errors_follow_the_module_hierarchy() {
  // Root and public prelude aliases
  let _: Option<configuration::ConfigurationError> = None;
  let _: Option<configuration::prelude::ConfigurationError> = None;
  let _: Option<configuration::__internal::prelude::ConfigurationError> = None;
  let _: Option<configuration::error::__internal::prelude::ConfigurationError> = None;

  // Unprefixed internal names
  let _: Option<configuration::Error> = None;
  let _: Option<configuration::__internal::prelude::Error> = None;
  let _: Option<configuration::error::Error> = None;
  let _: Option<configuration::error::prelude::Error> = None;
  let _: Option<configuration::error::__internal::prelude::Error> = None;

  let _: Option<configuration::Result<()>> = None;
  let _: Option<configuration::__internal::prelude::Result<()>> = None;
  let _: Option<configuration::__internal::prelude::ConfigurationResult<()>> = None;
  let _: Option<configuration::prelude::ConfigurationResult<()>> = None;
  let _: Option<configuration::error::Result<()>> = None;
  let _: Option<configuration::error::prelude::Result<()>> = None;
  let _: Option<configuration::error::__internal::prelude::Result<()>> = None;
  let _: Option<configuration::error::__internal::prelude::ConfigurationResult<()>> = None;

  let _: Option<configuration::Report<()>> = None;
  let _: Option<configuration::__internal::prelude::Report<()>> = None;
  let _: Option<configuration::__internal::prelude::ConfigurationReport<()>> = None;
  let _: Option<configuration::prelude::ConfigurationReport<()>> = None;
  let _: Option<configuration::error::Report<()>> = None;
  let _: Option<configuration::error::prelude::Report<()>> = None;
  let _: Option<configuration::error::__internal::prelude::Report<()>> = None;
  let _: Option<configuration::error::__internal::prelude::ConfigurationReport<()>> = None;
}

#[test]
fn vault_and_toolchain_follow_the_module_hierarchy() {
  // vault: prefix = "vault"
  let _: fn(&str, Option<&Path>) -> configuration::Result<PathBuf> = configuration::vault::expand_path;
  let _: fn(&str, Option<&Path>) -> configuration::Result<PathBuf> =
    configuration::vault::__internal::prelude::expand_path;
  let _: fn(&str, Option<&Path>) -> configuration::Result<PathBuf> =
    configuration::vault::prelude::vault_expand_path;
  let _: fn(&str, Option<&Path>) -> configuration::Result<PathBuf> =
    configuration::__internal::prelude::vault_expand_path;
  let _: fn(&str, Option<&Path>) -> configuration::Result<PathBuf> =
    configuration::prelude::configuration_vault_expand_path;
  let _: fn(&str, Option<&Path>) -> configuration::Result<PathBuf> =
    configuration::configuration_vault_expand_path;
  let _: fn(&str, Option<&Path>) -> configuration::Result<PathBuf> = configuration::vault_expand_path;

  let _: Option<configuration::vault::Source> = None;
  let _: Option<configuration::vault::__internal::prelude::Source> = None;
  let _: Option<configuration::vault::prelude::VaultSource> = None;
  let _: Option<configuration::__internal::prelude::VaultSource> = None;
  let _: Option<configuration::prelude::ConfigurationVaultSource> = None;
  let _: Option<configuration::ConfigurationVaultSource> = None;
  let _: Option<configuration::VaultSource> = None;

  let _: Option<configuration::vault::Choice> = None;
  let _: Option<configuration::vault::prelude::VaultChoice> = None;
  let _: Option<configuration::VaultChoice> = None;
  let _: Option<configuration::prelude::ConfigurationVaultChoice> = None;

  let _: Option<configuration::vault::Location> = None;
  let _: Option<configuration::vault::prelude::VaultLocation> = None;
  let _: Option<configuration::VaultLocation> = None;
  let _: Option<configuration::prelude::ConfigurationVaultLocation> = None;

  // toolchain: prefix = ""
  let _: Option<configuration::toolchain::Toolchain> = None;
  let _: Option<configuration::toolchain::__internal::prelude::Toolchain> = None;
  let _: Option<configuration::toolchain::prelude::Toolchain> = None;
  let _: Option<configuration::__internal::prelude::Toolchain> = None;
  let _: Option<configuration::prelude::ConfigurationToolchain> = None;
  let _: Option<configuration::ConfigurationToolchain> = None;
  let _: Option<configuration::Toolchain> = None;
}

#[test]
fn diagnostic_helpers_follow_the_module_hierarchy() {
  let _ = configuration::diagnostic::redact_toml_source;
  let _ = configuration::diagnostic::__internal::prelude::redact_toml_source;
  let _ = configuration::diagnostic::__internal::prelude::configuration_redact_toml_source;
  let _ = configuration::diagnostic::prelude::redact_toml_source;
  let _ = configuration::__internal::prelude::redact_toml_source;
  let _ = configuration::__internal::prelude::configuration_redact_toml_source;
  let _ = configuration::prelude::configuration_redact_toml_source;
  let _ = configuration::redact_toml_source;
  let _ = configuration::configuration_redact_toml_source;
}

#[test]
fn generated_constants_follow_the_module_hierarchy() {
  assert_eq!(
    configuration::__generated::prelude::GENERATED_APP_NAME,
    configuration::APP_NAME
  );
  assert_eq!(
    configuration::__generated::__internal::prelude::APP_NAME,
    configuration::APP_NAME
  );
  assert_eq!(
    configuration::__internal::prelude::GENERATED_APP_NAME,
    configuration::APP_NAME
  );
  assert_eq!(configuration::__internal::prelude::APP_NAME, configuration::APP_NAME);
  assert_eq!(configuration::prelude::APP_NAME, configuration::APP_NAME);
  assert_eq!(
    configuration::prelude::CONFIGURATION_GENERATED_APP_NAME,
    configuration::APP_NAME
  );
  assert_eq!(configuration::CONFIGURATION_GENERATED_APP_NAME, configuration::APP_NAME);

  assert_eq!(
    configuration::__generated::prelude::ENV_PREFIX,
    configuration::ENV_PREFIX
  );
  assert_eq!(
    configuration::__internal::prelude::ENV_PREFIX,
    configuration::ENV_PREFIX
  );
  assert_eq!(configuration::prelude::ENV_PREFIX, configuration::ENV_PREFIX);
  assert_eq!(
    configuration::prelude::CONFIGURATION_GENERATED_ENV_PREFIX,
    configuration::ENV_PREFIX
  );
  assert_eq!(
    configuration::CONFIGURATION_GENERATED_ENV_PREFIX,
    configuration::ENV_PREFIX
  );
}
