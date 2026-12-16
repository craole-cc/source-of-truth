//! Who may do it: the visibility contract shared by parser, validator,
//! selectors, and (P2) the HTTP authorization plane.
//!
//! `Visibility` is the single definition of §2.1: three strict levels, the
//! default is `private`, and unknown values fail closed.

use serde::{
  Deserialize,
  Serialize,
};

/// Access level of a single vault entry, read from its frontmatter.
///
/// The field is optional in frontmatter: absent parses as [`Private`], and an
/// unknown value is a validation error. Runtime consumers that must not fail
/// use [`Visibility::fail_closed`], which maps anything unparseable to
/// [`Private`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Visibility {
  /// Owner only (default — missing field parses as this).
  #[default]
  Private,
  /// App docs + team: collaborators with a session, plus owner.
  Internal,
  /// The world: anonymous read-only.
  Public,
}

/// A frontmatter `visibility` value that is not one of the three levels.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
#[error("visibility must be private, internal, or public, not `{0}`")]
pub struct UnknownVisibility(String);

impl Visibility {
  /// Validation-time parse: unknown values are an error.
  ///
  /// # Errors
  ///
  /// Returns [`UnknownVisibility`] when `value` is not `private`,
  /// `internal`, or `public`.
  pub fn try_parse(value: &str) -> Result<Self, UnknownVisibility> {
    match value {
      "private" => Ok(Self::Private),
      "internal" => Ok(Self::Internal),
      "public" => Ok(Self::Public),
      other => Err(UnknownVisibility(other.to_owned())),
    }
  }

  /// Runtime parse that fails closed: absent or unknown → [`Private`].
  #[must_use]
  pub fn fail_closed(value: Option<&str>) -> Self {
    value.and_then(|value| Self::try_parse(value).ok()).unwrap_or_default()
  }

  /// The canonical frontmatter spelling.
  #[must_use]
  pub const fn as_str(self) -> &'static str {
    match self {
      Self::Private => "private",
      Self::Internal => "internal",
      Self::Public => "public",
    }
  }

  /// Publishing eligibility (§2.1): only `public` entries enter projections.
  #[must_use]
  pub const fn is_public(self) -> bool {
    matches!(self, Self::Public)
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn parses_the_three_levels() {
    assert_eq!(Visibility::try_parse("private"), Ok(Visibility::Private));
    assert_eq!(Visibility::try_parse("internal"), Ok(Visibility::Internal));
    assert_eq!(Visibility::try_parse("public"), Ok(Visibility::Public));
  }

  #[test]
  fn unknown_values_are_validation_errors() {
    let error = Visibility::try_parse("banana").unwrap_err();
    assert_eq!(
      error.to_string(),
      "visibility must be private, internal, or public, not `banana`"
    );
  }

  #[test]
  fn runtime_parsing_fails_closed_to_private() {
    assert_eq!(Visibility::fail_closed(None), Visibility::Private);
    assert_eq!(Visibility::fail_closed(Some("banana")), Visibility::Private);
    assert_eq!(Visibility::fail_closed(Some("public")), Visibility::Public);
  }

  #[test]
  fn default_and_serialization_follow_the_frontmatter_contract() {
    assert_eq!(Visibility::default(), Visibility::Private);
    assert_eq!(serde_json::to_string(&Visibility::Public).unwrap(), "\"public\"");
    assert_eq!(
      serde_json::from_str::<Visibility>("\"internal\"").unwrap(),
      Visibility::Internal
    );
    assert!(serde_json::from_str::<Visibility>("\"banana\"").is_err());
  }

  #[test]
  fn only_public_entries_are_publishable() {
    assert!(Visibility::Public.is_public());
    assert!(!Visibility::Internal.is_public());
    assert!(!Visibility::Private.is_public());
  }
}
