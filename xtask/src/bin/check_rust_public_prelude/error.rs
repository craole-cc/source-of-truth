//! Typed failures while loading or inspecting rustdoc JSON.
use crate::__internal::prelude::*;

// ExitCode preserves the caller's plain stderr contract instead of a Report boundary.
pub type Result<T> = StdResult<T, Error>;

#[derive(Debug, thiserror::Error, miette::Diagnostic)]
pub enum Error {
  #[error("cannot read {}: {source}", path.display())]
  #[diagnostic(code(xtask::rustdoc_read))]
  Read {
    path: PathBuf,
    #[source]
    source: io::Error,
  },
  #[error("{source}")]
  #[diagnostic(code(xtask::rustdoc_json))]
  Json {
    #[source]
    source: serde_json::Error,
  },
  #[error("'{key}'")]
  #[diagnostic(code(xtask::rustdoc_missing_key))]
  Missing { key: String },
  #[error("{context} has an unexpected type")]
  #[diagnostic(code(xtask::rustdoc_type))]
  Type { context: &'static str },
}
