/// Values resolved at runtime from the environment and generated defaults.

#[macros::prelude(prefix = "resolved")]
pub mod __resolved {
  use crate::__internal::prelude::*;

  pub const STYLES_DIR: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/styles/");

  /// Absolute path to the workspace Tailwind input stylesheet.
  pub const TAILWIND_STYLESHEET: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../assets/styles/tailwind.css");

  /// Resolve the canonical workspace root from `PRJ_ROOT` or the build location.
  ///
  /// # Errors
  /// Returns an error if the workspace root cannot be resolved on disk.
  pub fn workspace_root() -> Result<PathBuf> {
    crate::external_os("PRJ_ROOT")
      .map_or_else(
        || PathBuf::from(concat!(env!("CARGO_MANIFEST_DIR"), "/..")),
        PathBuf::from,
      )
      .canonicalize()
      .map_err(Error::ResolveWorkspaceRoot)
  }

  /// Locate the runtime directory using `PRJ_CACHE` or the workspace cache default.
  #[must_use]
  pub fn runtime_dir(root: &Path) -> PathBuf {
    crate::external_os("PRJ_CACHE")
      .map_or_else(|| root.join(DEFAULT_CACHE_DIR), PathBuf::from)
      .join(RUN_DIR)
  }

  /// Whether the web server port was pinned through the environment.
  #[must_use]
  pub fn server_port_pinned() -> bool {
    crate::env_os("SERVER_PORT").is_some() || crate::external_os("PORT").is_some()
  }

  /// Ports the web server may bind: only the requested one when pinned,
  /// otherwise the requested port plus the configured fallback span.
  ///
  /// # Errors
  ///
  /// Returns an error if the requested server port is invalid.
  pub fn server_ports() -> Result<RangeInclusive<u16>> {
    let requested = server_port()?;
    let last = if server_port_pinned() {
      requested
    } else {
      requested.saturating_add(DEFAULT_SERVER_PORT_SPAN)
    };
    Ok(requested..=last)
  }

  /// Directory of public notes inside the selected vault root.
  #[must_use]
  pub fn public_notes_dir(vault_root: &Path) -> PathBuf {
    vault_root.join(DEFAULT_VAULT_PUBLIC)
  }

  /// Resolve the web server port from the environment or workspace defaults.
  ///
  /// # Errors
  ///
  /// Returns an error if the requested server port is invalid.
  pub fn server_port() -> Result<u16> {
    crate::env("SERVER_PORT")
      .or_else(|_| crate::external("PORT"))
      .map_or(Ok(DEFAULT_SERVER_PORT), |value| {
        value.parse().map_err(Error::InvalidServerPort)
      })
  }
}
