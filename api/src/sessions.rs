//! Collaborator browser sessions (§5.2): the cookie credential a
//! redeemed invite mints.
//!
//! Sessions persist beside the token and invite stores (hashed
//! secrets, `0600`, atomic writes) so an app restart does not strand
//! redeemed collaborators — their single-use invite cannot be
//! redeemed twice — while revoking an invite still kills every
//! session it bound.

#[allow(unused_imports)]
use crate::__internal::prelude::*;
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
use {
  crate::{
    principal::Role,
    tokens::{
      hex_digest,
      now_unix,
      random_hex,
      split_opaque,
    },
  },
  serde::{
    Deserialize,
    Serialize,
  },
  std::path::PathBuf,
};

/// Version stamp every session file carries.
const STORE_VERSION: u32 = 1;

/// Seconds a `last_used` timestamp may age before the next successful
/// resolution refreshes it (write-amplification guard, as in tokens).
const TOUCH_INTERVAL: u64 = 300;

/// Randomness bytes behind the public id (16 hex characters).
const ID_BYTES: usize = 8;

/// Randomness bytes behind the secret (64 hex characters).
const SECRET_BYTES: usize = 32;

/// Failure modes of the session store.
#[derive(Debug, thiserror::Error)]
pub enum SessionError {
  /// The session file exists but could not be read.
  #[error("session store could not be read: {0}")]
  Read(#[source] std::io::Error),
  /// The session file could not be written.
  #[error("session store could not be written: {0}")]
  Write(#[source] std::io::Error),
  /// The session file exists but is not a store this build understands.
  #[error("session store is corrupt: {0}")]
  Corrupt(String),
  /// The operating system refused to provide randomness.
  #[error("session randomness failed: {0}")]
  Random(#[source] getrandom::Error),
}

/// One stored session as the operator sees it: never carries the hash.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct SessionRecord {
  /// Public id, also the first component of the cookie value.
  pub id: String,
  /// Invite whose redemption created this session.
  pub invite_id: String,
  /// Role the session carries (§5.1).
  pub role: Role,
  /// Unix seconds of creation.
  pub created: u64,
  /// Unix seconds of the last successful resolution, if any.
  pub last_used: Option<u64>,
  /// Unix seconds after which the session stops resolving.
  pub expires: u64,
}

/// A freshly created session: the id plus the cookie value to set.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MintedSession {
  /// Public id of the new session.
  pub id: String,
  /// The cookie credential to hand to the browser: `v1.<id>.<secret>`.
  pub cookie_value: String,
}

/// On-disk shape: a versioned list of stored sessions.
#[derive(Deserialize, Serialize)]
struct SessionFile {
  version: u32,
  sessions: Vec<StoredSession>,
}

/// One entry as it is written to disk, hash included.
#[derive(Clone, Deserialize, Serialize)]
struct StoredSession {
  id: String,
  invite_id: String,
  role: Role,
  created: u64,
  last_used: Option<u64>,
  expires: u64,
  secret_hash: String,
}

impl StoredSession {
  fn into_record(self) -> SessionRecord {
    SessionRecord {
      id: self.id,
      invite_id: self.invite_id,
      role: self.role,
      created: self.created,
      last_used: self.last_used,
      expires: self.expires,
    }
  }
}

impl Default for SessionFile {
  fn default() -> Self {
    Self {
      version: STORE_VERSION,
      sessions: Vec::new(),
    }
  }
}

/// The §5.2 session store: create, resolve, list, revoke.
#[derive(Clone, Debug)]
pub struct SessionStore {
  path: PathBuf,
}

impl SessionStore {
  /// Opens the store at `path`, creating it on first write.
  #[must_use]
  pub const fn at(path: PathBuf) -> Self {
    Self { path }
  }

  /// Creates a session for `role` bound to `invite_id`, resolving
  /// until `expires` (unix seconds).
  ///
  /// # Errors
  ///
  /// Returns an error when the store cannot be read or written, is
  /// corrupt, or the operating system cannot provide randomness.
  pub fn create(&self, invite_id: &str, role: Role, expires: u64) -> Result<MintedSession, SessionError> {
    let mut file = self.read()?;
    let id = random_hex(ID_BYTES).map_err(SessionError::from)?;
    let secret = random_hex(SECRET_BYTES).map_err(SessionError::from)?;
    file.sessions.push(StoredSession {
      id: id.clone(),
      invite_id: invite_id.to_owned(),
      role,
      created: now_unix(),
      last_used: None,
      expires,
      secret_hash: hex_digest(secret.as_bytes()),
    });
    self.write(&file)?;
    let cookie_value = format!("v1.{id}.{secret}");
    Ok(MintedSession { id, cookie_value })
  }

  /// Lists the stored sessions without their hashes.
  ///
  /// # Errors
  ///
  /// Returns an error when the store cannot be read or is corrupt.
  pub fn list(&self) -> Result<Vec<SessionRecord>, SessionError> {
    Ok(
      self
        .read()?
        .sessions
        .into_iter()
        .map(StoredSession::into_record)
        .collect(),
    )
  }

  /// Resolves a cookie value to its session record: `Some` only for a
  /// live session whose secret matches and whose expiry is ahead.
  /// A successful resolution refreshes `last_used` once it is stale.
  #[must_use]
  pub fn resolve(&self, cookie_value: &str) -> Option<SessionRecord> {
    let (id, secret) = split_opaque(cookie_value)?;
    let file = self.read().ok()?;
    let session = file.sessions.iter().find(|session| session.id == id)?;
    if now_unix() >= session.expires || hex_digest(secret.as_bytes()) != session.secret_hash {
      return None;
    }
    self.touch(&file, id);
    Some(session.clone().into_record())
  }

  /// Revokes the session with `id`, reporting whether it existed.
  ///
  /// # Errors
  ///
  /// Returns an error when the store cannot be read or written, or is
  /// corrupt.
  pub fn revoke(&self, id: &str) -> Result<bool, SessionError> {
    let mut file = self.read()?;
    let before = file.sessions.len();
    file.sessions.retain(|session| session.id != id);
    let removed = file.sessions.len() != before;
    if removed {
      self.write(&file)?;
    }
    Ok(removed)
  }

  /// Revokes every session bound to `invite_id`, returning how many
  /// were removed (the §5.2 invite-revoke cascade).
  ///
  /// # Errors
  ///
  /// Returns an error when the store cannot be read or written, or is
  /// corrupt.
  pub fn revoke_by_invite(&self, invite_id: &str) -> Result<usize, SessionError> {
    let mut file = self.read()?;
    let before = file.sessions.len();
    file.sessions.retain(|session| session.invite_id != invite_id);
    let removed = before - file.sessions.len();
    if removed > 0 {
      self.write(&file)?;
    }
    Ok(removed)
  }

  fn read(&self) -> Result<SessionFile, SessionError> {
    let text = match std::fs::read_to_string(&self.path) {
      Ok(text) => text,
      Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(SessionFile::default()),
      Err(error) => return Err(SessionError::Read(error)),
    };
    let file: SessionFile = serde_json::from_str(&text).map_err(|error| SessionError::Corrupt(error.to_string()))?;
    if file.version != STORE_VERSION {
      return Err(SessionError::Corrupt(format!("unsupported version {}", file.version)));
    }
    Ok(file)
  }

  fn write(&self, file: &SessionFile) -> Result<(), SessionError> {
    if let Some(parent) = self.path.parent()
      && !parent.as_os_str().is_empty()
    {
      std::fs::create_dir_all(parent).map_err(SessionError::Write)?;
    }
    let mut name = self
      .path
      .file_name()
      .unwrap_or_else(|| std::ffi::OsStr::new("sessions"))
      .to_os_string();
    name.push(".tmp");
    let temporary = self.path.with_file_name(name);
    let _ = std::fs::remove_file(&temporary);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    options.mode(0o600);
    let text = serde_json::to_string_pretty(file).expect("session files serialize");
    {
      let mut handle = options.open(&temporary).map_err(SessionError::Write)?;
      std::io::Write::write_all(&mut handle, text.as_bytes()).map_err(SessionError::Write)?;
    }
    std::fs::rename(&temporary, &self.path).map_err(SessionError::Write)?;
    Ok(())
  }

  /// Refreshes `last_used` when the observed value is missing or stale,
  /// reloading first so a concurrent create is not clobbered.
  /// Best-effort: a failed touch never fails the resolution.
  fn touch(&self, observed: &SessionFile, id: &str) {
    let now = now_unix();
    let Some(session) = observed.sessions.iter().find(|session| session.id == id) else {
      return;
    };
    if !is_stale(session.last_used, now) {
      return;
    }
    let Ok(mut file) = self.read() else {
      return;
    };
    let Some(session) = file.sessions.iter_mut().find(|session| session.id == id) else {
      return;
    };
    session.last_used = Some(now);
    let _ = self.write(&file);
  }
}

fn is_stale(last_used: Option<u64>, now: u64) -> bool {
  last_used.is_none_or(|previous| now.saturating_sub(previous) > TOUCH_INTERVAL)
}

impl From<crate::tokens::TokenError> for SessionError {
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

  fn store(tag: &str) -> SessionStore {
    let directory = std::env::temp_dir().join(format!("sot-sessions-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("temporary session directory");
    SessionStore::at(directory.join("sessions.json"))
  }

  fn far_future() -> u64 {
    now_unix() + 86_400
  }

  #[test]
  fn created_session_resolves_until_revoked() {
    let store = store("resolve");
    let minted = store.create("invite-1", Role::Viewer, far_future()).expect("create");
    assert!(minted.cookie_value.starts_with(&format!("v1.{}.", minted.id)));
    let resolved = store.resolve(&minted.cookie_value).expect("resolve");
    assert_eq!(resolved.id, minted.id);
    assert_eq!(resolved.invite_id, "invite-1");
    assert_eq!(resolved.role, Role::Viewer);
    assert!(store.revoke(&minted.id).expect("revoke"));
    assert!(store.resolve(&minted.cookie_value).is_none());
    assert!(!store.revoke(&minted.id).expect("revoke again"));
  }

  #[test]
  fn expired_unknown_and_wrong_secret_sessions_fail_closed() {
    let store = store("closed");
    let expired = store.create("invite-1", Role::Viewer, 1).expect("create expired");
    assert!(
      store.resolve(&expired.cookie_value).is_none(),
      "1970 expiry is long past"
    );
    let live = store
      .create("invite-1", Role::Editor, far_future())
      .expect("create live");
    let wrong = format!("v1.{}.{}", live.id, "0".repeat(64));
    assert!(store.resolve(&wrong).is_none());
    assert!(store.resolve("garbage").is_none());
    assert!(store.resolve("").is_none());
  }

  #[test]
  fn revoke_by_invite_removes_only_bound_sessions() {
    let store = store("by-invite");
    store.create("invite-1", Role::Viewer, far_future()).expect("create");
    store.create("invite-1", Role::Viewer, far_future()).expect("create");
    let other = store
      .create("invite-2", Role::Editor, far_future())
      .expect("create other");
    assert_eq!(store.revoke_by_invite("invite-1").expect("revoke"), 2);
    assert_eq!(store.list().expect("list").len(), 1);
    assert!(store.resolve(&other.cookie_value).is_some());
  }

  #[test]
  fn the_secret_is_never_stored_in_plaintext() {
    let store = store("hash");
    let minted = store.create("invite-1", Role::Viewer, far_future()).expect("create");
    let secret = minted.cookie_value.split('.').nth(2).expect("secret component");
    let text = std::fs::read_to_string(&store.path).expect("store contents");
    assert!(!text.contains(secret), "secret must not appear in the store");
    assert!(text.contains("secret_hash"), "store records the hash");
  }

  #[test]
  fn a_corrupt_store_fails_closed() {
    let store = store("corrupt");
    store.create("invite-1", Role::Viewer, far_future()).expect("create");
    std::fs::write(&store.path, b"{ not json").expect("corrupt the store");
    assert!(matches!(store.list(), Err(SessionError::Corrupt(_))));
    assert!(store.resolve("v1.deadbeef.deadbeef").is_none());
  }
}
