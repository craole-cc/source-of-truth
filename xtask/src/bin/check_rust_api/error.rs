//! Failures reading Cargo metadata.
use crate::__internal::prelude::*;
// This CLI uses ExitCode to preserve its caller's plain output contract.
pub type Result<T> = StdResult<T, Error>;
#[derive(Debug, thiserror::Error, miette::Diagnostic)]
pub enum Error {
  #[error("cannot run cargo metadata: {source}")]
  #[diagnostic(code(xtask::metadata_spawn))]
  Spawn {
    #[source]
    source: io::Error,
  },
  #[error("cargo metadata exited with {status}")]
  #[diagnostic(code(xtask::metadata_status))]
  Status { status: std::process::ExitStatus },
  #[error("{source}")]
  #[diagnostic(code(xtask::metadata_json))]
  Json {
    #[source]
    source: serde_json::Error,
  },
  #[error("invalid Cargo metadata: {field}")]
  #[diagnostic(code(xtask::metadata_shape))]
  Shape { field: &'static str },
}
