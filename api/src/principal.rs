//! Who is calling: principals, scopes, and collaborator roles (§3.2, §5.1).

use {
  crate::visibility::Visibility,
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
}

impl Principal {
  /// Anonymous caller: read `public` only.
  #[must_use]
  pub fn anonymous() -> Self {
    Self {
      actor: Actor::Anonymous,
      scopes: Scopes::anonymous(),
    }
  }

  /// The local owner: everything.
  #[must_use]
  pub fn owner() -> Self {
    Self {
      actor: Actor::Owner,
      scopes: Scopes::owner(),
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
    }
  }

  /// A token with explicit scopes; omitted `--scope` means the default
  /// token (read `public`, §4.1 fail-closed).
  #[must_use]
  pub fn token(id: impl Into<String>, scopes: Scopes) -> Self {
    Self {
      actor: Actor::Token(id.into()),
      scopes,
    }
  }

  /// Whether this principal carries no credential (GitHub-style 404).
  #[must_use]
  pub const fn is_anonymous(&self) -> bool {
    self.actor.is_anonymous()
  }
}
