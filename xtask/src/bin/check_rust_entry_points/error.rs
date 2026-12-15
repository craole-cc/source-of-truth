//! Typed failures while loading or inspecting rustdoc JSON.
use crate::__internal::prelude::*;

// This CLI returns ExitCode to preserve its caller's plain stderr and status
// contract, so a miette Report alias is not used at its process boundary.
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
