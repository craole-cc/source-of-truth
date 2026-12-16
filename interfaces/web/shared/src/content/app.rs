#[macros::prelude(prefix = "app")]
pub mod app {
  pub const BRAND: &str = configuration::APP_NAME_LOWER;
  pub const TITLE: &str = configuration::APP_NAME;
  pub const STYLESHEET: &str = include_str!(concat!(env!("APP_STYLES_DIR"), "app.css"));
  pub const BACK_TO_HOME: &str = "Home";
  pub const HOME_LABEL: &str = configuration::HOME_LABEL;
}
