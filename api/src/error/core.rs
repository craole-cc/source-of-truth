use {
  crate::__internal::prelude::*,
  serde::{
    Deserialize,
    Serialize,
  },
};

/// Result of an API operation.
pub type Result<T> = StdResult<T, Error>;

/// Report returned at the API boundary.
pub type Report<T> = StdResult<T, Error>;

/// One API failure: stable [`ErrorCode`] plus a human message (never
/// carries entry content).
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct Error {
  /// Stable code clients branch on.
  pub code: ErrorCode,
  /// Human-readable detail.
  pub message: String,
}

impl Error {
  /// Builds an error from a code and message.
  #[must_use]
  pub fn new(code: ErrorCode, message: impl Into<String>) -> Self {
    Self {
      code,
      message: message.into(),
    }
  }

  /// `401 unauthorized` (§4.1): one message for every credential
  /// failure so the response never confirms whether a token exists.
  #[must_use]
  pub fn unauthorized() -> Self {
    Self::new(ErrorCode::Unauthorized, "invalid or expired token")
  }

  /// `403 forbidden`.
  #[must_use]
  pub fn forbidden() -> Self {
    Self::new(ErrorCode::Forbidden, "forbidden")
  }

  /// `404 not found`.
  #[must_use]
  pub fn not_found() -> Self {
    Self::new(ErrorCode::NotFound, "not found")
  }

  /// `409 revision conflict` with the conflict detail (§3.6).
  #[must_use]
  pub fn conflict(message: impl Into<String>) -> Self {
    Self::new(ErrorCode::RevisionConflict, message)
  }

  /// `422 validation`.
  #[must_use]
  pub fn validation(message: impl Into<String>) -> Self {
    Self::new(ErrorCode::Validation, message)
  }

  /// `500 internal`.
  #[must_use]
  pub fn internal(message: impl Into<String>) -> Self {
    Self::new(ErrorCode::Internal, message)
  }

  /// HTTP status for this error (§3.4).
  #[must_use]
  pub const fn status_code(&self) -> u16 {
    self.code.status_code()
  }
}

impl std::fmt::Display for Error {
  fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    formatter.write_str(&self.message)
  }
}

impl std::error::Error for Error {}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn codes_carry_their_wire_spelling_and_status() {
    assert_eq!(ErrorCode::Unauthorized.as_str(), "unauthorized");
    assert_eq!(ErrorCode::Unauthorized.status_code(), 401);
    assert_eq!(ErrorCode::Forbidden.as_str(), "forbidden");
    assert_eq!(ErrorCode::Forbidden.status_code(), 403);
    assert_eq!(ErrorCode::NotFound.status_code(), 404);
    assert_eq!(ErrorCode::RevisionConflict.status_code(), 409);
    assert_eq!(ErrorCode::Validation.status_code(), 422);
    assert_eq!(ErrorCode::Internal.status_code(), 500);
    let error = Error::conflict("the entry changed since it was opened");
    assert_eq!(error.status_code(), 409);
    assert_eq!(error.to_string(), "the entry changed since it was opened");
  }

  #[test]
  fn codes_serialize_snake_case() {
    let json = serde_json::to_string(&ErrorCode::RevisionConflict).expect("serialize");
    assert_eq!(json, "\"revision_conflict\"");
  }
}
