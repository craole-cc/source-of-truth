#[sot_macros::prelude(prefix = "theme")]
pub mod theme {
  pub const SWITCH_TO_DARK_LABEL: &str = "Switch to dark theme";
  pub const SWITCH_TO_LIGHT_LABEL: &str = "Switch to light theme";
  pub const SCRIPT: &str = include_str!(concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../../assets/scripts/theme-toggle.js"
  ));
}
