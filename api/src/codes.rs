//! Stable API error codes (§3.4): the wire spelling and HTTP status each
//! failure carries.

#[allow(unused_imports)]
use crate::__internal::prelude::*;
use serde::{
  Deserialize,
  Serialize,
};

/// Stable error codes of the API surface.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ErrorCode {
  /// Missing, malformed, unknown, or revoked bearer credential (§4.1).
  Unauthorized,
  /// Authenticated but not allowed (never used for anonymous callers).
  Forbidden,
  /// Missing, or hidden from an anonymous caller.
  NotFound,
  /// `If-Match`/revision precondition failed (§3.4, §3.6).
  RevisionConflict,
  /// The submitted entry failed the content contract.
  Validation,
  /// Unexpected internal failure.
  Internal,
}

impl ErrorCode {
  /// The canonical wire spelling.
  #[must_use]
  pub const fn as_str(self) -> &'static str {
    match self {
      Self::Unauthorized => "unauthorized",
      Self::Forbidden => "forbidden",
      Self::NotFound => "not_found",
      Self::RevisionConflict => "revision_conflict",
      Self::Validation => "validation",
      Self::Internal => "internal",
    }
  }

  /// HTTP status for the code (§3.4 mapping).
  #[must_use]
  pub const fn status_code(self) -> u16 {
    match self {
      Self::Unauthorized => 401,
      Self::Forbidden => 403,
      Self::NotFound => 404,
      Self::RevisionConflict => 409,
      Self::Validation => 422,
      Self::Internal => 500,
    }
  }
}
