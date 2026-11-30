#[sot_macros::prelude(prefix = "vault_search")]
pub mod vault_search {
  pub const TITLE: &str = "Vault Search";
  pub const STYLESHEET: &str = include_str!(concat!(env!("SOT_STYLES_DIR"), "vault.css"));
  pub const ROUTE: &str = "/vault";
  pub const ENTRY_ROUTE: &str = "/vault/entry";
  pub const LABEL: &str = "Search the vault";
  pub const DESCRIPTION: &str = "Search your local knowledge base and open an entry.";
  pub const SEARCH_PLACEHOLDER: &str = "Search notes, decisions, projects…";
  pub const SEARCH_BUTTON: &str = "Search";
  pub const REFRESH_BUTTON: &str = "Refresh index";
  pub const RETRY_BUTTON: &str = "Try setup again";
  pub const NOT_READY_HINT: &str = "Search becomes available after setup finishes.";
  pub const HOME_LINK: &str = "Private home";
  pub const NOTES_LINK: &str = "Public notes";
  pub const BACK_TO_RESULTS: &str = "Back to search";
  pub const SETUP_TITLE: &str = "Preparing your vault";
  pub const SETUP_BODY: &str =
    "The local search index is being prepared. This page will be ready as soon as setup finishes.";
  pub const FAILED_TITLE: &str = "Vault search needs attention";
  pub const FAILED_BODY: &str = "The local search index could not be prepared.";
  pub const READY_LABEL: &str = "Search is ready";
  pub const REFRESHING_LABEL: &str = "Refreshing the search index";
  pub const STALE_LABEL: &str = "Showing the last available index";
  pub const EMPTY_TITLE: &str = "No entries found";
  pub const EMPTY_BODY: &str = "Try a different phrase or a shorter search.";
  pub const PROMPT_TITLE: &str = "What would you like to find?";
  pub const PROMPT_BODY: &str = "Search across your local vault. Results stay on this device.";
  pub const SEARCH_ERROR_TITLE: &str = "Search could not be completed";
  pub const REFRESH_ERROR_TITLE: &str = "Refresh could not be completed";
  pub const ENTRY_ERROR_TITLE: &str = "Entry could not be opened";
  pub const SOURCE_LABEL: &str = "SOURCE";
  pub const RESULT_COUNT: &str = "Search results";
}
