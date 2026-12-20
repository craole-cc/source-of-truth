//! Failures inspecting bounded skill content.
use std::{
  io,
  path::PathBuf,
  result::Result as StdResult,
};
// ExitCode preserves the caller's plain output contract instead of a Report boundary.
pub type Result<T> = StdResult<T, Error>;
#[derive(Debug, thiserror::Error, miette::Diagnostic)]
pub enum Error {
  #[error("cannot read {}: {source}",path.display())]
  #[diagnostic(code(content::companion_io))]
  Io {
    path: PathBuf,
    #[source]
    source: io::Error,
  },
  #[error("cannot safely inspect content")]
  #[diagnostic(code(content::companion_invalid))]
  Invalid,
  #[error("private body exceeds the limit")]
  #[diagnostic(code(content::companion_limit))]
  TooLarge,
  #[error("invalid file size: {source}")]
  #[diagnostic(code(content::companion_size))]
  Size {
    #[source]
    source: std::num::TryFromIntError,
  },
}
