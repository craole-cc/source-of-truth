//! Per-entry/per-visibility collaborator grants (§6 Phase 2).
//!
//! The owner shares individual entries — or a whole visibility
//! band — with one invite-bound collaborator, under that invite's
//! subject.
//! Grants live in one versioned `0600` JSON file beside the token,
//! invite, and session stores. A grant widens exactly one subject's
//! access to exactly one target: scopes still govern everything
//! else, visibility changes stay owner-only (§3.3), and anonymous
//! callers have no subject to grant to. Revoking an invite revokes
//! its grants with it.

#[allow(unused_imports)]
use crate::__internal::prelude::*;
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
use {
  crate::{
    tokens::{
      now_unix,
      random_hex,
    },
    visibility::Visibility,
  },
  serde::{
    Deserialize,
    Serialize,
  },
  std::path::PathBuf,
};

/// Version stamp every grant file carries.
const STORE_VERSION: u32 = 1;

/// Randomness bytes behind the public id (16 hex characters).
const ID_BYTES: usize = 8;

/// Failure modes of the grant store.
#[derive(Debug, thiserror::Error)]
pub enum GrantError {
  /// The grant file exists but could not be read.
  #[error("grant store could not be read: {0}")]
  Read(#[source] std::io::Error),
  /// The grant file could not be written.
  #[error("grant store could not be written: {0}")]
  Write(#[source] std::io::Error),
  /// The grant file exists but is not a store this build understands.
  #[error("grant store is corrupt: {0}")]
  Corrupt(String),
  /// The operating system refused to provide randomness.
  #[error("grant randomness failed: {0}")]
  Random(#[source] getrandom::Error),
}

/// How far a grant reaches: `Write` includes `Read`.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Access {
  /// Observe the target (search hits and reads).
  Read,
  /// Read, save, and delete the target.
  Write,
}

impl Access {
  /// The form/CLI label of this access level.
  #[must_use]
  pub const fn label(self) -> &'static str {
    match self {
      Self::Read => "read",
      Self::Write => "write",
    }
  }

  /// Parses a form/CLI label; anything else is rejected, never defaulted.
  #[must_use]
  pub fn parse_label(text: &str) -> Option<Self> {
    match text {
      "read" => Some(Self::Read),
      "write" => Some(Self::Write),
      _ => None,
    }
  }

  /// Whether this grant satisfies a need: write covers read.
  #[must_use]
  pub const fn allows(self, needed: Self) -> bool {
    matches!((self, needed), (Self::Write, _) | (Self::Read, Self::Read))
  }
}

/// What a grant covers: one entry, or every entry in a visibility band.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub enum GrantTarget {
  /// A single entry id (its vault-relative path).
  Entry(String),
  /// Every entry at this visibility.
  Visibility(Visibility),
}

impl GrantTarget {
  /// Whether this target covers `entry_id` at `visibility`.
  #[must_use]
  pub fn covers(&self, entry_id: &str, visibility: Visibility) -> bool {
    match self {
      Self::Entry(id) => id == entry_id,
      Self::Visibility(band) => *band == visibility,
    }
  }
}

/// One stored grant as operators see it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct GrantRecord {
  /// Public id of the grant.
  pub id: String,
  /// Invite id the grant acts under (§5.2 subject).
  pub subject: String,
  /// Entry or visibility band covered.
  pub target: GrantTarget,
  /// Reach of the grant.
  pub access: Access,
  /// Unix seconds of creation.
  pub created: u64,
}

/// On-disk shape: a versioned list of stored grants.
#[derive(Deserialize, Serialize)]
struct GrantFile {
  version: u32,
  grants: Vec<StoredGrant>,
}

/// One grant as it is written to disk.
#[derive(Clone, Deserialize, Serialize)]
struct StoredGrant {
  id: String,
  subject: String,
  target: GrantTarget,
  access: Access,
  created: u64,
}

impl StoredGrant {
  fn into_record(self) -> GrantRecord {
    GrantRecord {
      id: self.id,
      subject: self.subject,
      target: self.target,
      access: self.access,
      created: self.created,
    }
  }
}

impl Default for GrantFile {
  fn default() -> Self {
    Self {
      version: STORE_VERSION,
      grants: Vec::new(),
    }
  }
}

/// The §6 grant store: grant, list, revoke, and allow checks, held in
/// one `0600` JSON file. Every failure mode fails closed: an
/// unreadable or corrupt store grants nothing.
#[derive(Clone, Debug)]
pub struct GrantStore {
  path: PathBuf,
}

impl GrantStore {
  /// Opens the store at `path`, creating it on first write.
  #[must_use]
  pub const fn at(path: PathBuf) -> Self {
    Self { path }
  }

  /// Grants `access` on `target` to `subject` (an invite id).
  /// Granting the same triple again returns the existing grant.
  ///
  /// # Errors
  ///
  /// Returns an error when the store cannot be read or written, is
  /// corrupt, or the operating system cannot provide randomness.
  pub fn grant(&self, subject: &str, target: GrantTarget, access: Access) -> Result<GrantRecord, GrantError> {
    let mut file = self.read()?;
    if let Some(existing) = file
      .grants
      .iter()
      .find(|grant| grant.subject == subject && grant.target == target && grant.access == access)
    {
      return Ok(existing.clone().into_record());
    }
    let stored = StoredGrant {
      id: random_hex(ID_BYTES).map_err(GrantError::from)?,
      subject: subject.to_owned(),
      target,
      access,
      created: now_unix(),
    };
    let record = stored.clone().into_record();
    file.grants.push(stored);
    self.write(&file)?;
    Ok(record)
  }

  /// Lists every stored grant.
  ///
  /// # Errors
  ///
  /// Returns an error when the store cannot be read or is corrupt.
  pub fn list(&self) -> Result<Vec<GrantRecord>, GrantError> {
    Ok(self.read()?.grants.into_iter().map(StoredGrant::into_record).collect())
  }

  /// Revokes the grant with `id`, reporting whether it existed.
  ///
  /// # Errors
  ///
  /// Returns an error when the store cannot be read or written, or is corrupt.
  pub fn revoke(&self, id: &str) -> Result<bool, GrantError> {
    let mut file = self.read()?;
    let before = file.grants.len();
    file.grants.retain(|grant| grant.id != id);
    let removed = file.grants.len() != before;
    if removed {
      self.write(&file)?;
    }
    Ok(removed)
  }

  /// Revokes every grant held by `subject`, returning how many were
  /// removed (the invite-revoke cascade).
  ///
  /// # Errors
  ///
  /// Returns an error when the store cannot be read or written, or is corrupt.
  pub fn revoke_by_subject(&self, subject: &str) -> Result<usize, GrantError> {
    let mut file = self.read()?;
    let before = file.grants.len();
    file.grants.retain(|grant| grant.subject != subject);
    let removed = before - file.grants.len();
    if removed > 0 {
      self.write(&file)?;
    }
    Ok(removed)
  }

  /// Whether `subject` may exercise `needed` on the entry at
  /// `visibility`. Any store failure answers `false` (fail closed).
  #[must_use]
  pub fn allows(&self, subject: &str, needed: Access, entry_id: &str, visibility: Visibility) -> bool {
    let Ok(file) = self.read() else {
      return false;
    };
    file
      .grants
      .iter()
      .any(|grant| grant.subject == subject && grant.access.allows(needed) && grant.target.covers(entry_id, visibility))
  }

  fn read(&self) -> Result<GrantFile, GrantError> {
    let text = match std::fs::read_to_string(&self.path) {
      Ok(text) => text,
      Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(GrantFile::default()),
      Err(error) => return Err(GrantError::Read(error)),
    };
    let file: GrantFile = serde_json::from_str(&text).map_err(|error| GrantError::Corrupt(error.to_string()))?;
    if file.version != STORE_VERSION {
      return Err(GrantError::Corrupt(format!("unsupported version {}", file.version)));
    }
    Ok(file)
  }

  fn write(&self, file: &GrantFile) -> Result<(), GrantError> {
    if let Some(parent) = self.path.parent()
      && !parent.as_os_str().is_empty()
    {
      std::fs::create_dir_all(parent).map_err(GrantError::Write)?;
    }
    let mut name = self
      .path
      .file_name()
      .unwrap_or_else(|| std::ffi::OsStr::new("grants"))
      .to_os_string();
    name.push(".tmp");
    let temporary = self.path.with_file_name(name);
    let _ = std::fs::remove_file(&temporary);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    options.mode(0o600);
    let text = serde_json::to_string_pretty(file).expect("grant files serialize");
    {
      let mut handle = options.open(&temporary).map_err(GrantError::Write)?;
      std::io::Write::write_all(&mut handle, text.as_bytes()).map_err(GrantError::Write)?;
    }
    std::fs::rename(&temporary, &self.path).map_err(GrantError::Write)?;
    Ok(())
  }
}

impl From<crate::tokens::TokenError> for GrantError {
  fn from(error: crate::tokens::TokenError) -> Self {
    match error {
      crate::tokens::TokenError::Read(source) => Self::Read(source),
      crate::tokens::TokenError::Write(source) => Self::Write(source),
      crate::tokens::TokenError::Corrupt(message) => Self::Corrupt(message),
      crate::tokens::TokenError::Random(source) => Self::Random(source),
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn store(tag: &str) -> GrantStore {
    let directory = std::env::temp_dir().join(format!("sot-grants-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("temporary grant directory");
    GrantStore::at(directory.join("grants.json"))
  }

  #[test]
  fn entry_grants_cover_one_entry_and_write_implies_read() {
    let store = store("entry");
    store
      .grant("invite-1", GrantTarget::Entry("private/plan.md".into()), Access::Write)
      .expect("grant");
    assert!(store.allows("invite-1", Access::Read, "private/plan.md", Visibility::Private));
    assert!(store.allows("invite-1", Access::Write, "private/plan.md", Visibility::Private));
    assert!(!store.allows("invite-1", Access::Read, "private/other.md", Visibility::Private));
    assert!(!store.allows("invite-2", Access::Read, "private/plan.md", Visibility::Private));
  }

  #[test]
  fn read_grants_do_not_write_and_visibility_grants_cover_the_band() {
    let store = store("band");
    store
      .grant("invite-1", GrantTarget::Visibility(Visibility::Private), Access::Read)
      .expect("grant");
    assert!(store.allows("invite-1", Access::Read, "private/anything.md", Visibility::Private));
    assert!(!store.allows("invite-1", Access::Write, "private/anything.md", Visibility::Private));
    assert!(!store.allows("invite-1", Access::Read, "internal/x.md", Visibility::Internal));
  }

  #[test]
  fn granting_the_same_triple_twice_is_idempotent() {
    let store = store("dup");
    let first = store
      .grant("invite-1", GrantTarget::Entry("a.md".into()), Access::Read)
      .expect("grant");
    let second = store
      .grant("invite-1", GrantTarget::Entry("a.md".into()), Access::Read)
      .expect("grant");
    assert_eq!(first.id, second.id);
    assert_eq!(store.list().expect("list").len(), 1);
  }

  #[test]
  fn revoke_and_revoke_by_subject_remove_grants() {
    let store = store("revoke");
    let one = store
      .grant("invite-1", GrantTarget::Entry("a.md".into()), Access::Read)
      .expect("grant");
    store
      .grant("invite-1", GrantTarget::Entry("b.md".into()), Access::Read)
      .expect("grant");
    store
      .grant("invite-2", GrantTarget::Entry("a.md".into()), Access::Read)
      .expect("grant");
    assert!(store.revoke(&one.id).expect("revoke"));
    assert!(!store.revoke(&one.id).expect("revoke again"));
    assert_eq!(store.revoke_by_subject("invite-1").expect("cascade"), 1);
    let remaining = store.list().expect("list");
    assert_eq!(remaining.len(), 1);
    assert_eq!(remaining[0].subject, "invite-2");
  }

  #[test]
  fn corrupt_store_grants_nothing() {
    let directory = std::env::temp_dir().join(format!("sot-grants-{}-corrupt", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("temporary grant directory");
    let path = directory.join("grants.json");
    std::fs::write(&path, "not json").expect("write corrupt store");
    let store = GrantStore::at(path);
    assert!(!store.allows("invite-1", Access::Read, "a.md", Visibility::Private));
    assert!(store.list().is_err());
  }

  #[test]
  fn writes_are_atomic_and_private() {
    let store = store("atomic");
    store
      .grant("invite-1", GrantTarget::Entry("a.md".into()), Access::Read)
      .expect("grant");
    #[cfg(unix)]
    {
      use std::os::unix::fs::PermissionsExt;
      let mode = std::fs::metadata(&store.path).expect("metadata").permissions().mode();
      assert_eq!(mode & 0o777, 0o600, "grant file mode {mode:o}");
    }
  }
}
