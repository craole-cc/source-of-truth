//! Collaborator invites (§5.2): single-use, time-limited links that are
//! themselves the credential (O5 — no passwords or email in v1).
//!
//! Like §4.1 tokens, an invite is an opaque `v1.<id>.<secret>` string
//! whose secret exists only as a SHA-256 hash in a `0600` JSON store
//! beside the token file. Redeeming an invite stamps `redeemed_at`
//! exactly once; previewing never mutates. Revoking returns the stored
//! record (with the session and token ids it bound) so the caller can
//! kill everything the invite ever granted.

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

/// Version stamp every invite file carries.
const STORE_VERSION: u32 = 1;

/// Randomness bytes behind the public id (16 hex characters).
const ID_BYTES: usize = 8;

/// Randomness bytes behind the secret (64 hex characters).
const SECRET_BYTES: usize = 32;

/// Failure modes of the invite store.
#[derive(Debug, thiserror::Error)]
pub enum InviteError {
  /// The invite file exists but could not be read.
  #[error("invite store could not be read: {0}")]
  Read(#[source] std::io::Error),
  /// The invite file could not be written.
  #[error("invite store could not be written: {0}")]
  Write(#[source] std::io::Error),
  /// The invite file exists but is not a store this build understands.
  #[error("invite store is corrupt: {0}")]
  Corrupt(String),
  /// The operating system refused to provide randomness.
  #[error("invite randomness failed: {0}")]
  Random(#[source] getrandom::Error),
}

/// One stored invite as the operator sees it: never carries the hash.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct InviteRecord {
  /// Public id, also the middle component of the opaque invite.
  pub id: String,
  /// Optional human label ("Alex"), shown on the redeem landing page.
  pub label: Option<String>,
  /// Role the redeemer receives (§5.1).
  pub role: Role,
  /// Unix seconds of creation.
  pub created: u64,
  /// Unix seconds after which the invite stops redeeming; `None` never.
  pub expires: Option<u64>,
  /// Unix seconds of the single successful redemption, if any.
  pub redeemed_at: Option<u64>,
  /// Session ids bound at redemption (killed on revoke).
  pub session_ids: Vec<String>,
  /// Tool token minted at redemption, if any (revoked on revoke).
  pub token_id: Option<String>,
}

/// A freshly created invite: the id plus the one and only presentation
/// of the secret that makes the redeem link.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MintedInvite {
  /// Public id of the new invite.
  pub id: String,
  /// The opaque credential to send: `v1.<id>.<secret>`.
  pub opaque: String,
}

/// On-disk shape: a versioned list of stored invites.
#[derive(Deserialize, Serialize)]
struct InviteFile {
  version: u32,
  invites: Vec<StoredInvite>,
}

/// One entry as it is written to disk, hash included.
#[derive(Clone, Deserialize, Serialize)]
struct StoredInvite {
  id: String,
  label: Option<String>,
  role: Role,
  created: u64,
  expires: Option<u64>,
  redeemed_at: Option<u64>,
  secret_hash: String,
  session_ids: Vec<String>,
  token_id: Option<String>,
}

impl StoredInvite {
  fn into_record(self) -> InviteRecord {
    InviteRecord {
      id: self.id,
      label: self.label,
      role: self.role,
      created: self.created,
      expires: self.expires,
      redeemed_at: self.redeemed_at,
      session_ids: self.session_ids,
      token_id: self.token_id,
    }
  }

  fn is_live(&self, now: u64) -> bool {
    self.redeemed_at.is_none() && self.expires.is_none_or(|expires| now < expires)
  }
}

impl Default for InviteFile {
  fn default() -> Self {
    Self {
      version: STORE_VERSION,
      invites: Vec::new(),
    }
  }
}

/// The §5.2 invite store: create, preview, redeem, bind, list, revoke.
#[derive(Clone, Debug)]
pub struct InviteStore {
  path: PathBuf,
}

impl InviteStore {
  /// Opens the store at `path`, creating it on first write.
  #[must_use]
  pub const fn at(path: PathBuf) -> Self {
    Self { path }
  }

  /// Creates an invite for `role`, optionally labelled and expiring at
  /// `expires` (unix seconds; `None` never expires).
  ///
  /// # Errors
  ///
  /// Returns an error when the store cannot be read or written, is
  /// corrupt, or the operating system cannot provide randomness.
  pub fn create(&self, label: Option<String>, role: Role, expires: Option<u64>) -> Result<MintedInvite, InviteError> {
    let mut file = self.read()?;
    let id = random_hex(ID_BYTES).map_err(InviteError::from)?;
    let secret = random_hex(SECRET_BYTES).map_err(InviteError::from)?;
    file.invites.push(StoredInvite {
      id: id.clone(),
      label,
      role,
      created: now_unix(),
      expires,
      redeemed_at: None,
      secret_hash: hex_digest(secret.as_bytes()),
      session_ids: Vec::new(),
      token_id: None,
    });
    self.write(&file)?;
    let opaque = format!("v1.{id}.{secret}");
    Ok(MintedInvite { id, opaque })
  }

  /// Finds one invite by public id, if it is still stored.
  ///
  /// # Errors
  ///
  /// Returns an error when the store cannot be read or is corrupt;
  /// an absent id is `None`, not an error.
  pub fn find(&self, id: &str) -> Result<Option<InviteRecord>, InviteError> {
    Ok(self.list()?.into_iter().find(|record| record.id == id))
  }

  /// Lists the stored invites without their hashes.
  ///
  /// # Errors
  ///
  /// Returns an error when the store cannot be read or is corrupt.
  pub fn list(&self) -> Result<Vec<InviteRecord>, InviteError> {
    Ok(
      self
        .read()?
        .invites
        .into_iter()
        .map(StoredInvite::into_record)
        .collect(),
    )
  }

  /// Answers what an opaque invite would grant, changing nothing:
  /// `Some` only for a live (unexpired, unredeemed) invite whose
  /// secret matches. The landing page previews from this, so merely
  /// opening the link can never burn it.
  #[must_use]
  pub fn preview(&self, opaque: &str) -> Option<InviteRecord> {
    let stored = self.verify(opaque)?;
    Some(stored.into_record())
  }

  /// Redeems an opaque invite exactly once: stamps `redeemed_at` and
  /// returns the invite. Returns `None` for anything that is not a
  /// live invite — malformed, unknown id, wrong secret, expired,
  /// already redeemed, or an unreadable/corrupt store (fail closed).
  #[must_use]
  pub fn redeem(&self, opaque: &str) -> Option<InviteRecord> {
    let (id, secret) = split_opaque(opaque)?;
    let mut file = self.read().ok()?;
    let stored = file.invites.iter_mut().find(|invite| invite.id == id)?;
    if !stored.is_live(now_unix()) || hex_digest(secret.as_bytes()) != stored.secret_hash {
      return None;
    }
    stored.redeemed_at = Some(now_unix());
    let record = stored.clone().into_record();
    self.write(&file).ok()?;
    Some(record)
  }

  /// Revokes the invite with `id`, returning its record (including the
  /// session and token ids it bound) when it existed.
  ///
  /// # Errors
  ///
  /// Returns an error when the store cannot be read or written, or is
  /// corrupt.
  pub fn revoke(&self, id: &str) -> Result<Option<InviteRecord>, InviteError> {
    let mut file = self.read()?;
    let position = file.invites.iter().position(|invite| invite.id == id);
    let Some(position) = position else {
      return Ok(None);
    };
    let removed = file.invites.remove(position);
    self.write(&file)?;
    Ok(Some(removed.into_record()))
  }

  /// Binds a redeemed session id to its invite, so revoking the invite
  /// can kill the session. Reports whether the invite exists.
  ///
  /// # Errors
  ///
  /// Returns an error when the store cannot be read or written, or is
  /// corrupt.
  pub fn bind_session(&self, invite_id: &str, session_id: &str) -> Result<bool, InviteError> {
    let mut file = self.read()?;
    let Some(invite) = file.invites.iter_mut().find(|invite| invite.id == invite_id) else {
      return Ok(false);
    };
    invite.session_ids.push(session_id.to_owned());
    self.write(&file)?;
    Ok(true)
  }

  /// Binds the tool token minted at redemption to its invite, so
  /// revoking the invite revokes the token. Reports whether the
  /// invite exists.
  ///
  /// # Errors
  ///
  /// Returns an error when the store cannot be read or written, or is
  /// corrupt.
  pub fn bind_token(&self, invite_id: &str, token_id: &str) -> Result<bool, InviteError> {
    let mut file = self.read()?;
    let Some(invite) = file.invites.iter_mut().find(|invite| invite.id == invite_id) else {
      return Ok(false);
    };
    invite.token_id = Some(token_id.to_owned());
    self.write(&file)?;
    Ok(true)
  }

  fn verify(&self, opaque: &str) -> Option<StoredInvite> {
    let (id, secret) = split_opaque(opaque)?;
    let file = self.read().ok()?;
    let stored = file.invites.iter().find(|invite| invite.id == id)?;
    if !stored.is_live(now_unix()) || hex_digest(secret.as_bytes()) != stored.secret_hash {
      return None;
    }
    Some(stored.clone())
  }

  fn read(&self) -> Result<InviteFile, InviteError> {
    let text = match std::fs::read_to_string(&self.path) {
      Ok(text) => text,
      Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(InviteFile::default()),
      Err(error) => return Err(InviteError::Read(error)),
    };
    let file: InviteFile = serde_json::from_str(&text).map_err(|error| InviteError::Corrupt(error.to_string()))?;
    if file.version != STORE_VERSION {
      return Err(InviteError::Corrupt(format!("unsupported version {}", file.version)));
    }
    Ok(file)
  }

  fn write(&self, file: &InviteFile) -> Result<(), InviteError> {
    if let Some(parent) = self.path.parent()
      && !parent.as_os_str().is_empty()
    {
      std::fs::create_dir_all(parent).map_err(InviteError::Write)?;
    }
    let mut name = self
      .path
      .file_name()
      .unwrap_or_else(|| std::ffi::OsStr::new("invites"))
      .to_os_string();
    name.push(".tmp");
    let temporary = self.path.with_file_name(name);
    let _ = std::fs::remove_file(&temporary);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    options.mode(0o600);
    let text = serde_json::to_string_pretty(file).expect("invite files serialize");
    {
      let mut handle = options.open(&temporary).map_err(InviteError::Write)?;
      std::io::Write::write_all(&mut handle, text.as_bytes()).map_err(InviteError::Write)?;
    }
    std::fs::rename(&temporary, &self.path).map_err(InviteError::Write)?;
    Ok(())
  }
}

impl From<crate::tokens::TokenError> for InviteError {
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

  fn store(tag: &str) -> InviteStore {
    let directory = std::env::temp_dir().join(format!("sot-invites-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("temporary invite directory");
    InviteStore::at(directory.join("invites.json"))
  }

  #[test]
  fn created_invite_previews_and_redeems_exactly_once() {
    let store = store("once");
    let minted = store.create(Some("Alex".into()), Role::Editor, None).expect("create");
    assert!(minted.opaque.starts_with(&format!("v1.{}.", minted.id)));
    let preview = store.preview(&minted.opaque).expect("preview");
    assert_eq!(preview.label.as_deref(), Some("Alex"));
    assert_eq!(preview.role, Role::Editor);
    assert!(
      store.preview(&minted.opaque).is_some(),
      "preview must not burn the invite"
    );
    let redeemed = store.redeem(&minted.opaque).expect("redeem");
    assert!(redeemed.redeemed_at.is_some());
    assert!(store.redeem(&minted.opaque).is_none(), "second redeem fails closed");
    assert!(
      store.preview(&minted.opaque).is_none(),
      "redeemed invites no longer preview"
    );
  }

  #[test]
  fn expired_and_wrong_secret_invites_fail_closed() {
    let store = store("expiry");
    let expired = store.create(None, Role::Viewer, Some(1)).expect("create");
    assert!(store.preview(&expired.opaque).is_none(), "1970 expiry is long past");
    assert!(store.redeem(&expired.opaque).is_none());
    let live = store.create(None, Role::Viewer, None).expect("create live");
    let wrong = format!("v1.{}.{}", live.id, "0".repeat(64));
    assert!(store.preview(&wrong).is_none());
    assert!(store.redeem(&wrong).is_none());
    assert!(store.preview("not-an-invite").is_none());
    assert!(store.redeem("").is_none());
  }

  #[test]
  fn the_secret_is_never_stored_in_plaintext() {
    let store = store("hash");
    let minted = store.create(None, Role::Viewer, None).expect("create");
    let secret = minted.opaque.split('.').nth(2).expect("secret component");
    let text = std::fs::read_to_string(&store.path).expect("store contents");
    assert!(!text.contains(secret), "secret must not appear in the store");
    assert!(text.contains("secret_hash"), "store records the hash");
  }

  #[test]
  fn revoke_returns_the_bound_record_and_removes_it() {
    let store = store("revoke");
    let minted = store.create(Some("Sam".into()), Role::Viewer, None).expect("create");
    assert!(store.bind_session(&minted.id, "session-1").expect("bind session"));
    assert!(store.bind_token(&minted.id, "token-1").expect("bind token"));
    let revoked = store.revoke(&minted.id).expect("revoke").expect("existed");
    assert_eq!(revoked.session_ids, ["session-1"]);
    assert_eq!(revoked.token_id.as_deref(), Some("token-1"));
    assert!(store.revoke(&minted.id).expect("revoke again").is_none());
    assert!(store.preview(&minted.opaque).is_none());
  }

  #[test]
  fn binding_an_unknown_invite_reports_false() {
    let store = store("bind-absent");
    assert!(!store.bind_session("nope", "session-1").expect("bind session"));
    assert!(!store.bind_token("nope", "token-1").expect("bind token"));
  }

  #[test]
  fn a_corrupt_store_fails_closed() {
    let store = store("corrupt");
    store.create(None, Role::Viewer, None).expect("create");
    std::fs::write(&store.path, b"{ not json").expect("corrupt the store");
    assert!(matches!(store.list(), Err(InviteError::Corrupt(_))));
    assert!(store.preview("v1.deadbeef.deadbeef").is_none());
    assert!(store.redeem("v1.deadbeef.deadbeef").is_none());
  }
}
