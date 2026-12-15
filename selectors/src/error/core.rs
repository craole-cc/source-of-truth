//! Typed failures for the selector.

use crate::__internal::prelude::*;

/// Result of a selector operation.
pub type Result<T> = StdResult<T, Error>;

/// Report returned by the selector process.
pub type Report<T> = miette::Result<T>;

/// Errors encountered while selecting entries.
#[derive(Debug, miette::Diagnostic, thiserror::Error)]
pub enum Error {
  /// An entry or selection context failed validation.
  #[error("{message}")]
  #[diagnostic(code(xtask::legacy_selector), help("Inspect the selected entry and retry."))]
  Validation {
    /// Description of the invalid selection context or entry.
    message: String,
  },

  /// Validation failed while parsing a field.
  #[error("{message}")]
  #[diagnostic(code(xtask::legacy_selector), help("Inspect the selected entry and retry."))]
  ValidationSource {
    /// The legacy message.
    message: String,
    /// The failure that produced the message.
    #[source]
    source: Box<dyn std::error::Error + Send + Sync>,
  },
  /// A rule path was outside the selected vault.
  #[error("rule is outside the selected vault: {path}")]
  #[diagnostic(code(sot_selectors::outside))]
  Outside {
    /// Path that did not belong to the selected vault.
    path: PathBuf,
    /// Failure to make the path relative to the vault.
    #[source]
    source: std::path::StripPrefixError,
  },
  /// A rule failed validation.
  #[error("invalid rule at {path}: {reason}")]
  #[diagnostic(code(sot_selectors::rule))]
  Rule {
    /// Rule file with invalid metadata.
    path: PathBuf,
    /// Reason its metadata was rejected.
    reason: &'static str,
  },
  /// A frontmatter header was not UTF-8.
  #[error("rule frontmatter is not UTF-8 at {path}")]
  #[diagnostic(code(sot_selectors::utf8))]
  Utf8 {
    /// Entry whose metadata was not valid UTF-8.
    path: PathBuf,
    /// UTF-8 decoding failure.
    #[source]
    source: std::str::Utf8Error,
  },
  /// A project map could not be decoded.
  #[error("invalid project map at {path}")]
  #[diagnostic(code(sot_selectors::map))]
  Map {
    /// Project map that could not be decoded.
    path: PathBuf,
    /// JSON decoding failure.
    #[source]
    source: serde_json::Error,
  },
  /// A selection context is invalid.
  #[error("invalid selection context: {0}")]
  #[diagnostic(code(sot_selectors::context))]
  Context(&'static str),
  /// A glob exceeds the supported pattern size.
  #[error("rule pattern exceeds the 1024-character limit")]
  #[diagnostic(code(sot_selectors::pattern_too_long))]
  PatternTooLong,
  /// Matching exceeded the work budget.
  #[error("rule matching exceeds its work budget")]
  #[diagnostic(code(sot_selectors::matching_budget))]
  MatchingBudgetExceeded,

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
