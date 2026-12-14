//! Typed failures for the selector.

use std::{
  io,
  path::PathBuf,
};

/// Result of a selector operation.
pub type Result<T> = std::result::Result<T, Error>;

/// Report returned by the selector process.
pub type Report<T> = miette::Result<T>;

/// Errors encountered while selecting entries.
#[derive(Debug, miette::Diagnostic, thiserror::Error)]
pub enum Error {
  /// Command-line arguments do not form a valid selection.
  #[error("invalid selector arguments")]
  #[diagnostic(code(xtask::invalid_arguments), help("Check the selector arguments and retry."))]
  InvalidArguments(#[source] clap::Error),
  /// Temporary bridge while individual selector cases are migrated.
  #[error("{message}")]
  #[diagnostic(code(xtask::legacy_selector), help("Inspect the selected entry and retry."))]
  Legacy { message: String },

  /// A legacy selector message that still needs to keep the parsing cause.
  #[error("{message}")]
  #[diagnostic(code(xtask::legacy_selector), help("Inspect the selected entry and retry."))]
  LegacyWithSource {
    /// The legacy message.
    message: String,
    /// The failure that produced the message.
    #[source]
    source: Box<dyn std::error::Error + Send + Sync>,
  },

  /// A filesystem operation failed.
  #[error("{operation}: {}", .path.display())]
  #[diagnostic(code(xtask::filesystem), help("Check the path and filesystem permissions."))]
  Filesystem {
    /// The attempted operation.
    operation: &'static str,
    /// The affected path.
    path: PathBuf,
    /// The filesystem failure.
    #[source]
    source: io::Error,
  },

  /// JSON output could not be produced.
  #[error("could not encode selector output")]
  #[diagnostic(code(xtask::encode_json), help("Check the selected data and retry."))]
  EncodeJson(#[source] serde_json::Error),

  /// A JSON input field was invalid.
  #[error("invalid JSON in {field}")]
  #[diagnostic(code(xtask::parse_json), help("Correct the named field."))]
  ParseJson {
    /// The controlled field name.
    field: &'static str,
    /// The JSON parser failure.
    #[source]
    source: serde_json::Error,
  },

  /// Input text is not UTF-8.
  #[error("entry frontmatter is not valid UTF-8")]
  #[diagnostic(code(xtask::invalid_utf8), help("Save the entry as UTF-8."))]
  InvalidUtf8(#[source] std::str::Utf8Error),

  /// A numeric version could not be parsed.
  #[error("entry version is not a positive integer")]
  #[diagnostic(code(xtask::version_parse), help("Supply a positive integer version."))]
  VersionParse(#[source] std::num::ParseIntError),

  /// A numeric confidence could not be parsed.
  #[error("entry confidence is not a number")]
  #[diagnostic(code(xtask::confidence_parse), help("Supply a number between zero and one."))]
  ConfidenceParse(#[source] std::num::ParseFloatError),
}
