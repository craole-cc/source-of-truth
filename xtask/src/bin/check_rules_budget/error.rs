//! Contextual budget and tokenizer errors.
use crate::__internal::prelude::*;
// This command returns ExitCode at its plain-text CLI boundary, so no Report alias is needed.
pub type Result<T> = StdResult<T, Error>;
#[derive(Debug, thiserror::Error, miette::Diagnostic)]
pub enum Error {
  #[error("{message}")]
  #[diagnostic(code(xtask::budget_invalid))]
  Invalid { message: &'static str },
  #[error("{operation} {}: {source}", path.display())]
  #[diagnostic(code(xtask::budget_io))]
  Io {
    operation: &'static str,
    path: PathBuf,
    #[source]
    source: io::Error,
  },
  #[error("cannot decode tokenizer entry: {source}")]
  #[diagnostic(code(xtask::budget_vocabulary))]
  Vocabulary {
    #[source]
    source: base64::DecodeError,
  },
  #[error("cannot parse tokenizer rank: {source}")]
  #[diagnostic(code(xtask::budget_rank))]
  Rank {
    #[source]
    source: std::num::ParseIntError,
  },
  #[error("tokenizer vocabulary is not UTF-8: {source}")]
  #[diagnostic(code(xtask::budget_utf8))]
  Utf8 {
    #[source]
    source: std::str::Utf8Error,
  },
  #[error("cannot initialize o200k_base: {source}")]
  #[diagnostic(code(xtask::budget_tokenizer))]
  Tokenizer {
    #[source]
    source: Box<dyn std::error::Error + Send + Sync>,
  },
}
