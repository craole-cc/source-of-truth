/// Result type for web shared operations.
pub type Result<T> = std::result::Result<T, Error>;

/// Miette report type for application entry points.
pub type Report<T> = miette::Result<T>;

/// Errors returned while serving shared web content.
#[derive(Debug, miette::Diagnostic, thiserror::Error)]
pub enum Error {
  /// The requested content could not be found.
  #[error("content not found: {0}")]
  ContentNotFound(String),

  /// The vault could not be prepared or saved.
  #[error("vault operation failed: {0}")]
  VaultOperation(String),
}
