#[sot_exports::prelude(prefix = "notes")]
pub mod notes {
  pub const TITLE: &str = "Public Notes";
  pub const STYLESHEET: &str = include_str!(concat!(env!("SOT_STYLES_DIR"), "notes.css"));
  pub const ROUTE: &str = "/notes";
}
