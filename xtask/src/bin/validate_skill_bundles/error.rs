//! Errors raised by bundle validation.
use crate::__internal::prelude::*;

// The completed CLI will return ExitCode because the caller consumes exact plain messages.
pub type Result<T> = StdResult<T, Error>;

#[derive(Debug, thiserror::Error, miette::Diagnostic)]
pub enum Error {
  #[error("{message}")]
  #[diagnostic(code(xtask::bundle_invalid))]
  Invalid { message: String },
  #[error("invalid double-quoted frontmatter scalar")]
  #[diagnostic(code(xtask::bundle_scalar_json))]
  ScalarJson {
    #[source]
    source: serde_json::Error,
  },
  #[error("SKILL.md frontmatter is not UTF-8")]
  #[diagnostic(code(xtask::bundle_frontmatter_utf8))]
  FrontmatterUtf8 {
    #[source]
    source: std::str::Utf8Error,
  },
}

impl Error {
  pub fn invalid(message: impl Into<String>) -> Self {
    Self::Invalid {
      message: message.into(),
    }
  }
}
