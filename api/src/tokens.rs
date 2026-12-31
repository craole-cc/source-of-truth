//! §4.1 bearer tokens: opaque `v1.<id>.<secret>` credentials whose
//! secrets exist only as SHA-256 hashes.
//!
//! The store is a single versioned JSON file that consumers locate with
//! `configuration::tokens_path`. Writes land in a temporary sibling and
//! rename into place with `0600` permissions on Unix. Every failure
//! mode fails closed: a corrupt file stops minting and listing with
//! [`TokenError::Corrupt`] while [`TokenStore::verify`] simply returns
//! `None`.

#[allow(unused_imports)]
use crate::__internal::prelude::*;
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
use {
  crate::principal::{
    Principal,
    Scopes,
  },
  serde::{
    Deserialize,
    Serialize,
  },
  sha2::{
    Digest,
    Sha256,
  },
  std::path::PathBuf,
};

/// Version stamp every token file carries.
const STORE_VERSION: u32 = 1;

/// Seconds a `last_used` timestamp may age before the next successful
/// verification refreshes it (write-amplification guard).
const TOUCH_INTERVAL: u64 = 300;

/// Randomness bytes behind the public id (16 hex characters).
const ID_BYTES: usize = 8;

/// Randomness bytes behind the secret (64 hex characters).
const SECRET_BYTES: usize = 32;

/// Failure modes of the token store.
#[derive(Debug, thiserror::Error)]
pub enum TokenError {
  /// The token file exists but could not be read.
  #[error("token store could not be read: {0}")]
  Read(#[source] std::io::Error),
  /// The token file could not be written.
  #[error("token store could not be written: {0}")]
  Write(#[source] std::io::Error),
  /// The token file exists but is not a store this build understands.
  #[error("token store is corrupt: {0}")]
  Corrupt(String),
  /// The operating system refused to provide randomness.
  #[error("token randomness failed: {0}")]
  Random(#[source] getrandom::Error),
}

/// One stored token as the operator sees it: never carries the hash.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct TokenRecord {
  /// Public id, also the middle component of the opaque token.
  pub id: String,
  /// Operator-chosen label.
  pub name: String,
  /// Grant sets the token carries (§3.2).
  pub scopes: Scopes,
  /// Unix seconds of creation.
  pub created: u64,
  /// Unix seconds of the last successful verification, if any.
  pub last_used: Option<u64>,
  /// Invite that minted this token at redemption (§5.2), if any.
  /// Verified principals carry it as their grant subject (§6).
  pub invite_id: Option<String>,
}

/// A freshly minted token: the id plus the one and only presentation of
/// the secret.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Minted {
  /// Public id of the new token.
  pub id: String,
  /// The opaque credential to hand to the caller: `v1.<id>.<secret>`.
  pub opaque: String,
}

/// On-disk shape: a versioned list of stored tokens.
#[derive(Deserialize, Serialize)]
struct TokenFile {
  version: u32,
  tokens: Vec<StoredToken>,
}

/// One entry as it is written to disk, hash included.
#[derive(Deserialize, Serialize)]
struct StoredToken {
  id: String,
  name: String,
  scopes: Scopes,
  created: u64,
  last_used: Option<u64>,
  /// Binding to the redeeming invite (§5.2); absent in stores written
  /// before invite-bound minting existed.
  #[serde(default)]
  invite_id: Option<String>,
  secret_hash: String,
}

impl StoredToken {
  fn into_record(self) -> TokenRecord {
    TokenRecord {
      id: self.id,
      name: self.name,
      scopes: self.scopes,
      created: self.created,
      last_used: self.last_used,
      invite_id: self.invite_id,
    }
  }
}

impl Default for TokenFile {
  fn default() -> Self {
    Self {
      version: STORE_VERSION,
      tokens: Vec::new(),
    }
  }
}

/// The §4.1 token store: mint, list, revoke, and verify opaque bearer
/// tokens held in one `0600` JSON file.
#[derive(Clone, Debug)]
pub struct TokenStore {
  path: PathBuf,
}

impl TokenStore {
  /// Opens the store at `path`, creating it on first write.
  #[must_use]
  pub const fn at(path: PathBuf) -> Self {
    Self { path }
  }

  /// Mints a new token and returns its one and only secret presentation.
  ///
  /// # Errors
  ///
  /// Returns an error when the store cannot be read or written, is
  /// corrupt, or the operating system cannot provide randomness.
  pub fn mint(&self, name: &str, scopes: Scopes) -> Result<Minted, TokenError> {
    self.mint_inner(name, scopes, None)
  }

  /// Mints a token bound to the invite whose redemption created it
  /// (§5.2), so verified principals carry the invite as grant subject.
  ///
  /// # Errors
  ///
  /// Returns an error under the same conditions as [`TokenStore::mint`].
  pub fn mint_for_invite(&self, name: &str, scopes: Scopes, invite_id: &str) -> Result<Minted, TokenError> {
    self.mint_inner(name, scopes, Some(invite_id.to_owned()))
  }

  fn mint_inner(&self, name: &str, scopes: Scopes, invite_id: Option<String>) -> Result<Minted, TokenError> {
    let mut file = self.read()?;
    let id = random_hex(ID_BYTES)?;
    let secret = random_hex(SECRET_BYTES)?;
    file.tokens.push(StoredToken {
      id: id.clone(),
      name: name.to_owned(),
      scopes,
      created: now_unix(),
      last_used: None,
      invite_id,
      secret_hash: hex_digest(secret.as_bytes()),
    });
    self.write(&file)?;
    let opaque = format!("v1.{id}.{secret}");
    Ok(Minted { id, opaque })
  }

  /// Lists the stored tokens without their hashes.
  ///
  /// # Errors
  ///
  /// Returns an error when the store cannot be read or is corrupt.
  pub fn list(&self) -> Result<Vec<TokenRecord>, TokenError> {
    Ok(self.read()?.tokens.into_iter().map(StoredToken::into_record).collect())
  }

  /// Revokes the token with `id`, reporting whether it existed.
  ///
  /// # Errors
  ///
  /// Returns an error when the store cannot be read or written, or is
  /// corrupt.
  pub fn revoke(&self, id: &str) -> Result<bool, TokenError> {
    let mut file = self.read()?;
    let before = file.tokens.len();
    file.tokens.retain(|token| token.id != id);
    let removed = file.tokens.len() != before;
    if removed {
      self.write(&file)?;
    }
    Ok(removed)
  }

  /// Verifies an opaque token and returns the principal it authorizes.
  ///
  /// Returns `None` for anything that is not a live token: a malformed
  /// string, an unknown id, a wrong secret, a revoked token, or an
  /// unreadable or corrupt store (fail closed). A successful
  /// verification refreshes `last_used` once it is stale.
  #[must_use]
  pub fn verify(&self, opaque: &str) -> Option<Principal> {
    let (id, secret) = split_opaque(opaque)?;
    let file = self.read().ok()?;
    let token = file.tokens.iter().find(|token| token.id == id)?;
    if hex_digest(secret.as_bytes()) != token.secret_hash {
      return None;
    }
    self.touch(&file, id);
    Some(token.invite_id.as_ref().map_or_else(
      || Principal::token(id, token.scopes.clone()),
      |invite_id| Principal::token_for_invite(id, invite_id, token.scopes.clone()),
    ))
  }

  fn read(&self) -> Result<TokenFile, TokenError> {
    let text = match std::fs::read_to_string(&self.path) {
      Ok(text) => text,
      Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(TokenFile::default()),
      Err(error) => return Err(TokenError::Read(error)),
    };
    let file: TokenFile = serde_json::from_str(&text).map_err(|error| TokenError::Corrupt(error.to_string()))?;
    if file.version != STORE_VERSION {
      return Err(TokenError::Corrupt(format!("unsupported version {}", file.version)));
    }
    Ok(file)
  }

  fn write(&self, file: &TokenFile) -> Result<(), TokenError> {
    if let Some(parent) = self.path.parent()
      && !parent.as_os_str().is_empty()
    {
      std::fs::create_dir_all(parent).map_err(TokenError::Write)?;
    }
    let mut name = self
      .path
      .file_name()
      .unwrap_or_else(|| std::ffi::OsStr::new("tokens"))
      .to_os_string();
    name.push(".tmp");
    let temporary = self.path.with_file_name(name);
    let _ = std::fs::remove_file(&temporary);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    options.mode(0o600);
    let text = serde_json::to_string_pretty(file).expect("token files serialize");
    {
      let mut handle = options.open(&temporary).map_err(TokenError::Write)?;
      std::io::Write::write_all(&mut handle, text.as_bytes()).map_err(TokenError::Write)?;
    }
    std::fs::rename(&temporary, &self.path).map_err(TokenError::Write)?;
    Ok(())
  }

  /// Refreshes `last_used` when the observed value is missing or stale,
  /// reloading first so a concurrent mint is not clobbered. Best-effort:
  /// a failed touch never fails the verification that triggered it.
  fn touch(&self, observed: &TokenFile, id: &str) {
    let now = now_unix();
    let Some(token) = observed.tokens.iter().find(|token| token.id == id) else {
      return;
    };
    if !is_stale(token.last_used, now) {
      return;
    }
    let Ok(mut file) = self.read() else {
      return;
    };
    let Some(token) = file.tokens.iter_mut().find(|token| token.id == id) else {
      return;
    };
    token.last_used = Some(now);
    let _ = self.write(&file);
  }
}

/// Formats a unix timestamp as `YYYY-MM-DD HH:MM:SS` in UTC.
///
/// The civil-from-days reconstruction runs entirely in `u64`: for any
/// post-1970 timestamp the intermediate era arithmetic stays non-negative,
/// so no signed conversion (and no truncating cast) is needed.
#[must_use]
pub fn format_timestamp(unix: u64) -> String {
  let days = unix / 86_400;
  let seconds_of_day = unix % 86_400;
  let (hour, minute, second) = (
    seconds_of_day / 3_600,
    (seconds_of_day % 3_600) / 60,
    seconds_of_day % 60,
  );
  let shifted = days + 719_468;
  let era = shifted / 146_097;
  let day_of_era = shifted - era * 146_097;
  let year_of_era = (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
  let year = year_of_era + era * 400;
  let day_of_year = day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
  let month_index = (5 * day_of_year + 2) / 153;
  let day = day_of_year - (153 * month_index + 2) / 5 + 1;
  let month = if month_index < 10 {
    month_index + 3
  } else {
    month_index - 9
  };
  let year = if month <= 2 { year + 1 } else { year };
  format!("{year:04}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}")
}

pub(crate) fn split_opaque(opaque: &str) -> Option<(&str, &str)> {
  let mut parts = opaque.split('.');
  match (parts.next(), parts.next(), parts.next(), parts.next()) {
    (Some("v1"), Some(id), Some(secret), None) if !id.is_empty() && !secret.is_empty() => Some((id, secret)),
    _ => None,
  }
}

fn is_stale(last_used: Option<u64>, now: u64) -> bool {
  last_used.is_none_or(|previous| now.saturating_sub(previous) > TOUCH_INTERVAL)
}

pub(crate) fn now_unix() -> u64 {
  std::time::SystemTime::now()
    .duration_since(std::time::UNIX_EPOCH)
    .map_or(0, |elapsed| elapsed.as_secs())
}

pub(crate) fn random_hex(byte_len: usize) -> Result<String, TokenError> {
  let mut bytes = vec![0_u8; byte_len];
  getrandom::getrandom(&mut bytes).map_err(TokenError::Random)?;
  Ok(hex_encode(&bytes))
}

pub(crate) fn hex_digest(bytes: &[u8]) -> String {
  hex_encode(&Sha256::digest(bytes))
}

fn hex_encode(bytes: &[u8]) -> String {
  use std::fmt::Write;
  let mut text = String::with_capacity(bytes.len() * 2);
  for byte in bytes {
    write!(text, "{byte:02x}").expect("writing to a string cannot fail");
  }
  text
}

#[cfg(test)]
mod tests {
  use super::*;

  fn store(tag: &str) -> TokenStore {
    let directory = std::env::temp_dir().join(format!("sot-tokens-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("temporary token directory");
    TokenStore::at(directory.join("tokens.json"))
  }

  #[test]
  fn invite_bound_tokens_carry_the_invite_as_subject() {
    let store = store("invite-bound");
    let minted = store
      .mint_for_invite("alex", Scopes::editor(), "invite-9")
      .expect("mint");
    let principal = store.verify(&minted.opaque).expect("verify");
    assert_eq!(principal.invite_subject(), Some("invite-9"));
    assert_eq!(principal.actor, crate::Actor::Token(minted.id));
    let listed = store.list().expect("list");
    assert_eq!(listed[0].invite_id.as_deref(), Some("invite-9"));

    let plain = store.mint("plain", Scopes::anonymous()).expect("mint");
    assert_eq!(store.verify(&plain.opaque).expect("verify").invite_subject(), None);
  }

  #[test]
  fn legacy_store_without_invite_binding_still_verifies() {
    // A store file written before invite-bound minting existed: the
    // `invite_id` field is absent and must default to `None`.
    let directory = std::env::temp_dir().join(format!("sot-tokens-{}-legacy", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("temporary token directory");
    let path = directory.join("tokens.json");
    let secret = "ab".repeat(32);
    let legacy = format!(
      "{{\"version\":1,\"tokens\":[{{\"id\":\"0123456789abcdef\",\"name\":\"old\",\"scopes\":{{\"read\":[\"public\"],\"write\":[],\"admin\":false}},\"created\":1,\"last_used\":null,\"secret_hash\":\"{}\"}}]}}",
      hex_digest(secret.as_bytes())
    );
    std::fs::write(&path, legacy).expect("write legacy store");
    let store = TokenStore::at(path);
    let principal = store.verify(&format!("v1.0123456789abcdef.{secret}")).expect("verify");
    assert_eq!(principal.invite_subject(), None);
    assert_eq!(store.list().expect("list")[0].invite_id, None);
  }

  #[test]
  fn mint_returns_an_opaque_that_verifies_to_the_token_principal() {
    let store = store("mint");
    let minted = store.mint("notebook", Scopes::anonymous()).expect("mint");
    assert!(minted.opaque.starts_with(&format!("v1.{}.", minted.id)));
    let principal = store.verify(&minted.opaque).expect("verify");
    assert_eq!(principal.actor, crate::Actor::Token(minted.id));
    assert_eq!(principal.scopes, Scopes::anonymous());
  }

  #[test]
  fn the_secret_is_never_stored_in_plaintext() {
    let store = store("hash");
    let minted = store.mint("notebook", Scopes::anonymous()).expect("mint");
    let secret = minted.opaque.split('.').nth(2).expect("secret component");
    let text = std::fs::read_to_string(&store.path).expect("store contents");
    assert!(!text.contains(secret), "secret must not appear in the store");
    assert!(text.contains("secret_hash"), "store records the hash");
  }

  #[test]
  fn list_reports_records_without_hashes() {
    let store = store("list");
    store.mint("first", Scopes::anonymous()).expect("mint");
    store.mint("second", Scopes::owner()).expect("mint");
    let records = store.list().expect("list");
    assert_eq!(records.len(), 2);
    let names: Vec<&str> = records.iter().map(|record| record.name.as_str()).collect();
    assert_eq!(names, ["first", "second"]);
    let text = serde_json::to_string(&records).expect("serialize");
    assert!(!text.contains("secret_hash"));
  }

  #[test]
  fn revoke_removes_only_the_named_token() {
    let store = store("revoke");
    let first = store.mint("first", Scopes::anonymous()).expect("mint");
    let second = store.mint("second", Scopes::anonymous()).expect("mint");
    assert!(store.revoke(&first.id).expect("revoke"));
    assert!(store.verify(&first.opaque).is_none());
    assert!(store.verify(&second.opaque).is_some());
    assert!(!store.revoke(&first.id).expect("revoke again"));
  }

  #[test]
  fn verification_fails_closed_on_malformed_unknown_and_revoked_tokens() {
    let store = store("verify");
    let minted = store.mint("notebook", Scopes::anonymous()).expect("mint");
    assert!(store.verify("").is_none());
    assert!(store.verify("v1").is_none());
    assert!(store.verify("v1.only-two").is_none());
    assert!(store.verify("v2.nope.nope").is_none());
    let unknown = format!("v1.{}.{}", "0".repeat(16), "0".repeat(64));
    assert!(store.verify(&unknown).is_none());
    let wrong_secret = format!("v1.{}.{}", minted.id, "0".repeat(64));
    assert!(store.verify(&wrong_secret).is_none());
    store.revoke(&minted.id).expect("revoke");
    assert!(store.verify(&minted.opaque).is_none());
  }

  #[test]
  fn a_corrupt_store_stops_minting_but_verification_fails_closed() {
    let store = store("corrupt");
    store.mint("notebook", Scopes::anonymous()).expect("mint");
    std::fs::write(&store.path, b"{ not json").expect("corrupt the store");
    assert!(matches!(
      store.mint("second", Scopes::anonymous()),
      Err(TokenError::Corrupt(_))
    ));
    assert!(matches!(store.list(), Err(TokenError::Corrupt(_))));
    assert!(matches!(store.revoke("anything"), Err(TokenError::Corrupt(_))));
    assert!(store.verify("v1.deadbeef.deadbeef").is_none());
  }

  #[test]
  fn writes_are_atomic_and_private() {
    let store = store("perms");
    store.mint("notebook", Scopes::anonymous()).expect("mint");
    #[cfg(unix)]
    {
      use std::os::unix::fs::PermissionsExt;
      let mode = std::fs::metadata(&store.path).expect("metadata").permissions().mode();
      assert_eq!(mode & 0o777, 0o600);
    }
    let leftovers: Vec<_> = std::fs::read_dir(store.path.parent().expect("parent"))
      .expect("read dir")
      .map(|entry| entry.expect("directory entry").file_name())
      .filter(|name| name.to_string_lossy().ends_with(".tmp"))
      .collect();
    assert!(leftovers.is_empty(), "temporary files must be renamed away");
  }

  #[test]
  fn timestamps_reconstruct_the_utc_calendar() {
    assert_eq!(format_timestamp(0), "1970-01-01 00:00:00");
    assert_eq!(format_timestamp(946_684_800), "2000-01-01 00:00:00");
    assert_eq!(format_timestamp(1_704_067_200), "2024-01-01 00:00:00");
    assert_eq!(format_timestamp(1_735_689_661), "2025-01-01 00:01:01");
  }

  #[test]
  fn a_missing_store_reads_as_empty() {
    let directory = std::env::temp_dir().join(format!("sot-tokens-{}-absent", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    let store = TokenStore::at(directory.join("absent").join("tokens.json"));
    assert_eq!(store.list().expect("missing is empty"), [] as [TokenRecord; 0]);
  }
}
