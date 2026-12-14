//! Typed failures for shared web operations.

use crate::__internal::prelude::*;

/// Result type for web shared operations.
pub type Result<T> = StdResult<T, Error>;

/// Diagnostic report for application entry points.
pub type Report<T> = MietteResult<T>;

/// Errors returned while serving shared web content.
#[derive(Debug, miette::Diagnostic, thiserror::Error)]
pub enum Error {
  /// The entry changed since it was opened.
  #[error("the entry changed since it was opened")]
  #[diagnostic(
    code(web_shared::vault_save_conflict),
    help("Preserve your changes and reload the entry.")
  )]
  VaultSaveConflict,
  /// The requested content could not be found.
  #[error("content not found: {}", .path.display())]
  #[diagnostic(code(web_shared::content_not_found), help("Choose an existing entry."))]
  ContentNotFound {
    /// The requested path.
    path: PathBuf,
  },

  /// A vault operation failed with its underlying diagnostic.
  #[error("vault operation failed")]
  #[diagnostic(code(web_shared::vault_operation), help("Inspect the underlying vault error."))]
  VaultOperation {
    /// The underlying vault diagnostic.
    #[source]
    #[diagnostic_source]
    source: Box<dyn Diagnostic + Send + Sync>,
  },
}
