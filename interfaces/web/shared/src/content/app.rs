#[sot_exports::prelude(prefix = "app")]
pub mod app {
  pub const BRAND: &str = "source of truth";
  pub const TITLE: &str = "Source of Truth";
  pub const STYLESHEET: &str = include_str!("../../../../../assets/styles/landing.css");
  pub const BACK_TO_HOME: &str = "Home";
  pub const HOME_LABEL: &str = "Source of Truth home";
}
