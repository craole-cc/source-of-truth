//! Typed failures for the content crate, grouped by submodule.

use crate::__internal::prelude::*;


/// Result of a content operation.
pub type Result<T> = StdResult<T, Error>;

/// Report returned by a content process.
pub type Report<T> = miette::Result<T>;

/// Content failures other than each submodule's own typed errors, which are
/// preserved unchanged as sources.
#[derive(Debug, miette::Diagnostic, thiserror::Error)]
pub enum Error {
  /// Bundle validation or scanning failed.
  #[error(transparent)]
  #[diagnostic(code(content::bundles_error))]
  Bundles(#[from] crate::bundles::Error),

  /// Companion-disclosure checking failed.
  #[error(transparent)]
  #[diagnostic(code(content::companions_error))]
  Companions(#[from] crate::companions::Error),

  /// Frontmatter parsing or selection failed.
  #[error(transparent)]
  #[diagnostic(code(content::frontmatter_error))]
  Frontmatter(#[from] crate::frontmatter::Error),

  /// Public mirror content-contract checking failed.
  #[error(transparent)]
  #[diagnostic(code(content::markdown_contract_error))]
  MarkdownContract(#[from] crate::markdown_contract::Error),

  /// Public projection staging failed.
  #[error(transparent)]
  #[diagnostic(code(content::projection_error))]
  Projection(#[from] crate::projection::Error),

  /// Working-tree read, edit, save, or delete failed.
  #[error(transparent)]
  #[diagnostic(code(content::working_error))]
  Working(#[from] crate::working::Error),
}
