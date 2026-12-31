//! Who is calling: principals, scopes, and collaborator roles (§3.2, §5.1).

use {
  crate::__internal::prelude::*,
  serde::{
    Deserialize,
    Serialize,
  },
  std::collections::BTreeSet,
};

/// Credential class of a [`Principal`].
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub enum Actor {
  /// No credential: read `public` only.
  Anonymous,
  /// A collaborator or owner session.
  Session(String),
  /// A personal access token (§4.1).
  Token(String),
  /// The local owner (bootstrap on loopback, or hosted owner login).
  Owner,
}

impl Actor {
  /// Whether this actor carries no credential at all.
  #[must_use]
  pub const fn is_anonymous(&self) -> bool {
    matches!(self, Self::Anonymous)
  }
}

/// What a principal may do: the fail-closed grant sets of §3.2.
#[derive(Clone, Debug, Default, Eq, PartialEq, Deserialize, Serialize)]
pub struct Scopes {
  /// Visibilities the principal may read.
  pub read: BTreeSet<Visibility>,
  /// Visibilities the principal may write.
  pub write: BTreeSet<Visibility>,
  /// Refresh the index, manage tokens/invites.
  pub admin: bool,
}

impl Scopes {
  /// All visibilities read and written, plus admin (owner).
  #[must_use]
  pub fn owner() -> Self {
    Self {
      read: BTreeSet::from([Visibility::Public, Visibility::Internal, Visibility::Private]),
      write: BTreeSet::from([Visibility::Public, Visibility::Internal, Visibility::Private]),
      admin: true,
    }
  }

  /// Read `public` only (anonymous, and the default token).
  #[must_use]
  pub fn anonymous() -> Self {
    Self {
      read: BTreeSet::from([Visibility::Public]),
      ..Self::default()
    }
  }

  /// Read `public` and `internal` (collaborator `viewer`, §5.1).
  #[must_use]
  pub fn viewer() -> Self {
    Self {
      read: BTreeSet::from([Visibility::Public, Visibility::Internal]),
      ..Self::default()
    }
  }

  /// Read `public` and `internal`, write `internal` (collaborator
  /// `editor`; `public` writes are owner-only by default, §3.2).
  #[must_use]
  pub fn editor() -> Self {
    Self {
      read: BTreeSet::from([Visibility::Public, Visibility::Internal]),
      write: BTreeSet::from([Visibility::Internal]),
      admin: false,
    }
  }

  /// Whether `visibility` is readable.
  #[must_use]
  pub fn can_read(&self, visibility: Visibility) -> bool {
    self.read.contains(&visibility)
  }

  /// Whether `visibility` is writable.
  #[must_use]
  pub fn can_write(&self, visibility: Visibility) -> bool {
    self.write.contains(&visibility)
  }
}

/// Collaborator role → scopes (§5.1). Per-entry grants are phase 2.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub enum Role {
  /// Read `public`, `internal`.
  Viewer,
  /// Read `public`, `internal`; write `internal`.
  Editor,
  /// Everything, including admin.
  Owner,
}

impl Role {
  /// The default grants of the role (§5.1).
  #[must_use]
  pub fn scopes(self) -> Scopes {
    match self {
      Self::Viewer => Scopes::viewer(),
      Self::Editor => Scopes::editor(),
      Self::Owner => Scopes::owner(),
    }
  }
}

/// The caller: credential class plus granted scopes.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct Principal {
  /// Credential class.
  pub actor: Actor,
  /// Fail-closed grants.
  pub scopes: Scopes,
  /// Invite id when this credential was redeemed from an invite
  /// (§5.2); per-entry/per-visibility grants (§6) key on it.
  /// `None` for the owner, anonymous, and standalone tokens.
  pub subject: Option<String>,
}

impl Principal {
  /// Anonymous caller: read `public` only.
  #[must_use]
  pub fn anonymous() -> Self {
    Self {
      actor: Actor::Anonymous,
      scopes: Scopes::anonymous(),
      subject: None,
    }
  }

  /// The local owner: everything.
  #[must_use]
  pub fn owner() -> Self {
    Self {
      actor: Actor::Owner,
      scopes: Scopes::owner(),
      subject: None,
    }
  }

  /// A session for a collaborator role (§5.1).
  #[must_use]
  pub fn session(id: impl Into<String>, role: Role) -> Self {
    Self {
      actor: Actor::Session(id.into()),
      scopes: match role {
        Role::Viewer => Scopes::viewer(),
        Role::Editor => Scopes::editor(),
        Role::Owner => Scopes::owner(),
      },
      subject: None,
    }
  }

  /// A session redeemed from an invite (§5.2): the invite id becomes
  /// the grant subject (§6), so per-entry shares survive the session
  /// expiring and being redeemed anew.
  #[must_use]
  pub fn session_for_invite(id: impl Into<String>, invite_id: impl Into<String>, role: Role) -> Self {
    Self {
      subject: Some(invite_id.into()),
      ..Self::session(id, role)
    }
  }

  /// A token with explicit scopes; omitted `--scope` means the default
  /// token (read `public`, §4.1 fail-closed).
  #[must_use]
  pub fn token(id: impl Into<String>, scopes: Scopes) -> Self {
    Self {
      actor: Actor::Token(id.into()),
      scopes,
      subject: None,
    }
  }

  /// A token minted at invite redemption (§5.2), bound to the invite
  /// so grants (§6) key on the same subject as the browser session.
  #[must_use]
  pub fn token_for_invite(id: impl Into<String>, invite_id: impl Into<String>, scopes: Scopes) -> Self {
    Self {
      subject: Some(invite_id.into()),
      ..Self::token(id, scopes)
    }
  }

  /// Whether this principal carries no credential (GitHub-style 404).
  #[must_use]
  pub const fn is_anonymous(&self) -> bool {
    self.actor.is_anonymous()
  }

  /// The grant subject (invite id) this principal acts under, if any.
  #[must_use]
  pub fn invite_subject(&self) -> Option<&str> {
    self.subject.as_deref()
  }
}

/// A `--scope` string outside the §4.1 grammar.
#[derive(Debug, Eq, PartialEq, thiserror::Error)]
#[error(
  "unknown scope `{0}` (expected read:public, read:internal, read:private, write:public, write:internal, write:private, admin)"
)]
pub struct ScopeError(String);

/// Display order for [`Scopes`]: openest visibility first, then `admin`.
const LEVELS: [(Visibility, &str); 3] = [
  (Visibility::Public, "public"),
  (Visibility::Internal, "internal"),
  (Visibility::Private, "private"),
];

impl std::str::FromStr for Scopes {
  type Err = ScopeError;

  /// Parses comma-separated `read:<visibility>`, `write:<visibility>`,
  /// and `admin` terms (§4.1). Whitespace around a term is ignored;
  /// anything outside the grammar is rejected rather than defaulted.
  fn from_str(value: &str) -> Result<Self, ScopeError> {
    let mut scopes = Self::default();
    for term in value.split(',').map(str::trim) {
      if term == "admin" {
        scopes.admin = true;
        continue;
      }
      let Some((access, level)) = term.split_once(':') else {
        return Err(ScopeError(term.to_owned()));
      };
      let visibility = Visibility::try_parse(level).map_err(|_| ScopeError(term.to_owned()))?;
      match access {
        "read" => {
          scopes.read.insert(visibility);
        }
        "write" => {
          scopes.write.insert(visibility);
        }
        _ => return Err(ScopeError(term.to_owned())),
      }
    }
    Ok(scopes)
  }
}

impl std::fmt::Display for Scopes {
  fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    let mut terms: Vec<String> = Vec::new();
    for (visibility, label) in LEVELS {
      if self.read.contains(&visibility) {
        terms.push(format!("read:{label}"));
      }
    }
    for (visibility, label) in LEVELS {
      if self.write.contains(&visibility) {
        terms.push(format!("write:{label}"));
      }
    }
    if self.admin {
      terms.push("admin".to_owned());
    }
    formatter.write_str(&terms.join(","))
  }
}

#[cfg(test)]
mod tests {
  use {
    super::*,
    std::str::FromStr,
  };

  #[test]
  fn invite_subjects_ride_only_invite_bound_credentials() {
    assert_eq!(Principal::owner().invite_subject(), None);
    assert_eq!(Principal::anonymous().invite_subject(), None);
    assert_eq!(Principal::session("s1", Role::Editor).invite_subject(), None);
    assert_eq!(Principal::token("t1", Scopes::anonymous()).invite_subject(), None);
    let session = Principal::session_for_invite("s1", "invite-9", Role::Viewer);
    assert_eq!(session.invite_subject(), Some("invite-9"));
    assert_eq!(session.actor, Actor::Session("s1".to_owned()));
    let token = Principal::token_for_invite("t1", "invite-9", Scopes::editor());
    assert_eq!(token.invite_subject(), Some("invite-9"));
    assert_eq!(token.actor, Actor::Token("t1".to_owned()));
  }

  #[test]
  fn scopes_parse_from_the_grammar() {
    let scopes = Scopes::from_str("read:public,read:internal,write:internal,admin").expect("valid");
    assert_eq!(scopes.read, BTreeSet::from([Visibility::Public, Visibility::Internal]));
    assert_eq!(scopes.write, BTreeSet::from([Visibility::Internal]));
    assert!(scopes.admin);
  }

  #[test]
  fn scopes_round_trip_through_display() {
    for text in [
      "read:public",
      "read:public,read:internal,read:private",
      "read:public,write:internal,admin",
      "admin",
      "write:private",
      "read:private,write:public,write:private,admin",
    ] {
      let scopes = Scopes::from_str(text).expect("valid");
      let displayed = scopes.to_string();
      assert_eq!(
        Scopes::from_str(&displayed).expect("roundtrip"),
        scopes,
        "display of {text}"
      );
    }
  }

  #[test]
  fn scopes_display_orders_visibilities_open_first() {
    let scopes = Scopes::from_str("admin,write:private,read:private,read:public,write:internal").expect("valid");
    assert_eq!(
      scopes.to_string(),
      "read:public,read:private,write:internal,write:private,admin"
    );
  }

  #[test]
  fn scopes_reject_terms_outside_the_grammar() {
    for rejected in [
      "",
      "read",
      "read:",
      "read:everything",
      "admin:true",
      "execute:public",
      "read:public,",
      "read:public;write:internal",
      "READ:public",
    ] {
      assert!(Scopes::from_str(rejected).is_err(), "should reject {rejected:?}");
    }
  }

  #[test]
  fn scopes_parse_rejects_an_unknown_visibility_with_the_term_in_the_message() {
    let error = Scopes::from_str("read:bogus").expect_err("invalid");
    assert!(error.to_string().contains("read:bogus"), "{error}");
    assert!(error.to_string().contains("read:public"), "{error}");
  }
}
