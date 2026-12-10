use sot_configuration as configuration;

#[test]
fn resolved_values_follow_the_module_hierarchy() {
  assert_eq!(configuration::__resolved::STYLES_DIR, configuration::STYLES_DIR);
  assert_eq!(
    configuration::__resolved::prelude::RESOLVED_STYLES_DIR,
    configuration::STYLES_DIR
  );
  assert_eq!(
    configuration::prelude::CONFIGURATION_RESOLVED_STYLES_DIR,
    configuration::STYLES_DIR
  );
  assert_eq!(
    configuration::CONFIGURATION_RESOLVED_STYLES_DIR,
    configuration::STYLES_DIR
  );
  let _: fn() -> configuration::Result<u16> = configuration::__resolved::server_port;
  let _: fn() -> configuration::Result<u16> = configuration::__resolved::__internal::prelude::server_port;
  let _: fn() -> configuration::Result<u16> = configuration::__resolved::prelude::resolved_server_port;
  let _: fn() -> configuration::Result<u16> = configuration::__internal::prelude::resolved_server_port;
  let _: fn() -> configuration::Result<u16> = configuration::prelude::configuration_resolved_server_port;
  let _: fn() -> configuration::Result<u16> = configuration::configuration_resolved_server_port;
}

#[test]
fn errors_and_generated_constants_follow_the_module_hierarchy() {
  let _: Option<configuration::error::Error> = None;
  let _: Option<configuration::error::__internal::prelude::Error> = None;
  let _: Option<configuration::error::prelude::ErrorError> = None;
  let _: Option<configuration::__internal::prelude::ErrorError> = None;
  let _: Option<configuration::prelude::ConfigurationErrorError> = None;
  let _: Option<configuration::ConfigurationErrorError> = None;
  assert_eq!(
    configuration::__generated::prelude::GENERATED_APP_NAME,
    configuration::APP_NAME
  );
  assert_eq!(
    configuration::__internal::prelude::GENERATED_APP_NAME,
    configuration::APP_NAME
  );
  assert_eq!(
    configuration::prelude::CONFIGURATION_GENERATED_APP_NAME,
    configuration::APP_NAME
  );
  assert_eq!(configuration::CONFIGURATION_GENERATED_APP_NAME, configuration::APP_NAME);
}
