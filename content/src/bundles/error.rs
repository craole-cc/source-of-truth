//! Errors raised by bundle validation.
use std::{
  fmt,
  io,
  result::Result as StdResult,
};

// The CLI returns ExitCode because callers consume exact plain messages.
pub type Result<T> = StdResult<T, Error>;

#[derive(Debug, thiserror::Error, miette::Diagnostic)]
pub enum Error {
  #[error("{message}")]
  #[diagnostic(code(content::bundle_invalid))]
  Invalid { message: String },
  #[error("invalid double-quoted frontmatter scalar")]
  #[diagnostic(code(content::bundle_scalar_json))]
  ScalarJson {
    #[source]
    source: serde_json::Error,
  },
  #[error("SKILL.md frontmatter is not UTF-8")]
  #[diagnostic(code(content::bundle_frontmatter_utf8))]
  FrontmatterUtf8 {
    #[source]
    source: std::str::Utf8Error,
  },
  #[error("bundle could not be read safely")]
  #[diagnostic(code(content::bundle_io))]
  Io {
    #[source]
    source: io::Error,
  },
}

impl Error {
  pub fn invalid(message: impl Into<String>) -> Self {
    Self::Invalid {
      message: message.into(),
    }
  }
}

/// Render an OS error the way Python's `str(OSError)` does: `[Errno 2] No such
/// file or directory: '--owner-records'`.
pub fn os_error_message(error: &io::Error, path: &std::path::Path) -> String {
  let code = error.raw_os_error().unwrap_or_default();
  let text = io::Error::from_raw_os_error(code).to_string();
  let text = text.strip_suffix(&format!(" (os error {code})")).unwrap_or(&text);
  format!("[Errno {code}] {text}: '{}'", PathDisplay(path))
}

struct PathDisplay<'a>(&'a std::path::Path);

impl fmt::Display for PathDisplay<'_> {
  fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
    write!(formatter, "{}", self.0.display())
  }
}
