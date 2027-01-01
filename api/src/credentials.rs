//! Invited-collaborator sign-in credentials (§6 Phase 2).
//!
//! At redemption a collaborator may set an email + password. The
//! password is stored only as an Argon2id PHC string; the email is
//! the sign-in name and is unique per vault, normalized to
//! lowercase. Verifying a password mints nothing by itself — the
//! engine resolves the invite it belongs to and creates a session
//! under that invite's subject, so grants and audit history
//! survive session expiry. Every failure path is indistinguishable
//! (`None`, after paying a dummy verification for unknown emails).

#[allow(unused_imports)]
use crate::__internal::prelude::*;
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
use {
  crate::tokens::now_unix,
  argon2::{
    Argon2,
    PasswordHash,
    PasswordHasher,
    PasswordVerifier,
    password_hash::{
      Error as PasswordHashError,
      SaltString,
    },
  },
  serde::{
    Deserialize,
    Serialize,
  },
  std::{
    path::PathBuf,
    sync::OnceLock,
  },
};

/// Version stamp every credential file carries.
const STORE_VERSION: u32 = 1;

/// Minimum password length in characters.
const MIN_PASSWORD_CHARS: usize = 8;

/// Maximum password length in bytes (hashing-cost guard).
const MAX_PASSWORD_BYTES: usize = 1024;

/// Failure modes of the credential store.
#[derive(Debug, thiserror::Error)]
pub enum CredentialError {
  /// The credential file exists but could not be read.
  #[error("credential store could not be read: {0}")]
  Read(#[source] std::io::Error),
  /// The credential file could not be written.
  #[error("credential store could not be written: {0}")]
  Write(#[source] std::io::Error),
  /// The credential file exists but is not a store this build understands.
  #[error("credential store is corrupt: {0}")]
  Corrupt(String),
  /// Password hashing itself failed.
  #[error("password hashing failed: {0}")]
  Hash(#[from] PasswordHashError),
  /// The operating-system entropy source was unavailable.
  #[error("entropy source unavailable: {0}")]
  Entropy(#[source] getrandom::Error),
  /// The email address does not look like `local@domain.tld`.
  #[error("that email address looks invalid")]
  InvalidEmail,
  /// The password is shorter than the minimum.
  #[error("password must be at least {MIN_PASSWORD_CHARS} characters")]
  WeakPassword,
  /// The password exceeds the maximum length.
  #[error("password is too long")]
  PasswordTooLong,
  /// The email is already registered to another invite.
  #[error("that email is already registered; sign in instead")]
  EmailTaken,
}

/// Normalizes and lightly validates an email address: trimmed,
/// lowercased, one `@`, a dotted domain, no whitespace or controls.
/// Returns `None` for anything else — never a best guess.
#[must_use]
pub fn normalize_email(raw: &str) -> Option<String> {
  let email = raw.trim().to_lowercase();
  let (local, domain) = email.split_once('@')?;
  if local.is_empty()
    || domain.is_empty()
    || domain.contains('@')
    || !domain.contains('.')
    || domain.starts_with('.')
    || domain.ends_with('.')
    || email.chars().any(|ch| ch.is_whitespace() || ch.is_control())
  {
    return None;
  }
  Some(email)
}

/// Enforces the password policy shared by redemption and sign-in.
///
/// # Errors
///
/// [`CredentialError::WeakPassword`] below the minimum length,
/// [`CredentialError::PasswordTooLong`] above the maximum.
pub fn validate_password(password: &str) -> Result<(), CredentialError> {
  if password.chars().count() < MIN_PASSWORD_CHARS {
    return Err(CredentialError::WeakPassword);
  }
  if password.len() > MAX_PASSWORD_BYTES {
    return Err(CredentialError::PasswordTooLong);
  }
  Ok(())
}

/// One stored credential as operators see it (never the hash).
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct CredentialRecord {
  /// Invite the credential belongs to (the grant subject).
  pub invite_id: String,
  /// Normalized sign-in email.
  pub email: String,
  /// Unix seconds of registration.
  pub created: u64,
}

/// On-disk shape: a versioned list of stored credentials.
#[derive(Deserialize, Serialize)]
struct CredentialFile {
  version: u32,
  credentials: Vec<StoredCredential>,
}

/// One credential as it is written to disk.
#[derive(Clone, Deserialize, Serialize)]
struct StoredCredential {
  invite_id: String,
  email: String,
  password_hash: String,
  created: u64,
}

impl StoredCredential {
  fn into_record(self) -> CredentialRecord {
    CredentialRecord {
      invite_id: self.invite_id,
      email: self.email,
      created: self.created,
    }
  }
}

impl Default for CredentialFile {
  fn default() -> Self {
    Self {
      version: STORE_VERSION,
      credentials: Vec::new(),
    }
  }
}

/// The §6 credential store: register, verify, list, revoke — one
/// `0600` JSON file beside the token, invite, and session stores.
/// Verification fails closed: any store failure answers `None`.
#[derive(Clone, Debug)]
pub struct CredentialStore {
  path: PathBuf,
}

impl CredentialStore {
  /// Opens the store at `path`, creating it on first write.
  #[must_use]
  pub const fn at(path: PathBuf) -> Self {
    Self { path }
  }

  /// Registers `password` for `invite_id` under the normalized
  /// `email`. Re-registering the same email (for any invite) is
  /// [`CredentialError::EmailTaken`].
  ///
  /// # Errors
  ///
  /// [`CredentialError::InvalidEmail`],
  /// [`CredentialError::WeakPassword`] /
  /// [`CredentialError::PasswordTooLong`] from
  /// [`validate_password`], [`CredentialError::EmailTaken`], hashing
  /// failures, and store read/write/corruption failures.
  pub fn set(&self, invite_id: &str, email: &str, password: &str) -> Result<CredentialRecord, CredentialError> {
    let email = normalize_email(email).ok_or(CredentialError::InvalidEmail)?;
    validate_password(password)?;
    let mut file = self.read()?;
    if file.credentials.iter().any(|stored| stored.email == email) {
      return Err(CredentialError::EmailTaken);
    }
    let stored = StoredCredential {
      invite_id: invite_id.to_owned(),
      email,
      password_hash: hash_password(password)?,
      created: now_unix(),
    };
    let record = stored.clone().into_record();
    file.credentials.push(stored);
    self.write(&file)?;
    Ok(record)
  }

  /// Whether `email` (normalized) could be registered: valid shape
  /// and not already taken. Any store failure answers `false`.
  #[must_use]
  pub fn email_available(&self, email: &str) -> bool {
    let Some(email) = normalize_email(email) else {
      return false;
    };
    let Ok(file) = self.read() else {
      return false;
    };
    !file.credentials.iter().any(|stored| stored.email == email)
  }

  /// Verifies `password` for `email`, returning the invite id the
  /// credential belongs to. Unknown emails pay a dummy verification
  /// so timing does not enumerate accounts; every failure is `None`.
  #[must_use]
  pub fn verify(&self, email: &str, password: &str) -> Option<String> {
    let normalized = normalize_email(email);
    let found = normalized.and_then(|email| {
      let file = self.read().ok()?;
      file.credentials.into_iter().find(|stored| stored.email == email)
    });
    match found {
      Some(stored) if verify_password(password, &stored.password_hash) => Some(stored.invite_id),
      Some(_) => None,
      None => {
        let _ = verify_password(password, &dummy_hash());
        None
      }
    }
  }

  /// The sign-in email registered for `invite_id`, if any.
  #[must_use]
  pub fn email_for_invite(&self, invite_id: &str) -> Option<String> {
    self
      .list()
      .ok()?
      .into_iter()
      .find(|record| record.invite_id == invite_id)
      .map(|record| record.email)
  }

  /// Lists every stored credential.
  ///
  /// # Errors
  ///
  /// Returns an error when the store cannot be read or is corrupt.
  pub fn list(&self) -> Result<Vec<CredentialRecord>, CredentialError> {
    Ok(
      self
        .read()?
        .credentials
        .into_iter()
        .map(StoredCredential::into_record)
        .collect(),
    )
  }

  /// Revokes every credential held by `invite_id`, returning how
  /// many were removed (the invite-revoke cascade).
  ///
  /// # Errors
  ///
  /// Returns an error when the store cannot be read or written, or
  /// is corrupt.
  pub fn revoke_by_invite(&self, invite_id: &str) -> Result<usize, CredentialError> {
    let mut file = self.read()?;
    let before = file.credentials.len();
    file.credentials.retain(|stored| stored.invite_id != invite_id);
    let removed = before - file.credentials.len();
    if removed > 0 {
      self.write(&file)?;
    }
    Ok(removed)
  }

  fn read(&self) -> Result<CredentialFile, CredentialError> {
    let text = match std::fs::read_to_string(&self.path) {
      Ok(text) => text,
      Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(CredentialFile::default()),
      Err(error) => return Err(CredentialError::Read(error)),
    };
    let file: CredentialFile =
      serde_json::from_str(&text).map_err(|error| CredentialError::Corrupt(error.to_string()))?;
    if file.version != STORE_VERSION {
      return Err(CredentialError::Corrupt(format!(
        "unsupported version {}",
        file.version
      )));
    }
    Ok(file)
  }

  fn write(&self, file: &CredentialFile) -> Result<(), CredentialError> {
    if let Some(parent) = self.path.parent()
      && !parent.as_os_str().is_empty()
    {
      std::fs::create_dir_all(parent).map_err(CredentialError::Write)?;
    }
    let mut name = self
      .path
      .file_name()
      .unwrap_or_else(|| std::ffi::OsStr::new("credentials"))
      .to_os_string();
    name.push(".tmp");
    let temporary = self.path.with_file_name(name);
    let _ = std::fs::remove_file(&temporary);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    options.mode(0o600);
    let text = serde_json::to_string_pretty(file).expect("credential files serialize");
    {
      let mut handle = options.open(&temporary).map_err(CredentialError::Write)?;
      std::io::Write::write_all(&mut handle, text.as_bytes()).map_err(CredentialError::Write)?;
    }
    std::fs::rename(&temporary, &self.path).map_err(CredentialError::Write)?;
    Ok(())
  }
}

/// Argon2id PHC string for `password` under a fresh random salt.
fn hash_password(password: &str) -> Result<String, CredentialError> {
  let mut bytes = [0u8; 16];
  getrandom::getrandom(&mut bytes).map_err(CredentialError::Entropy)?;
  let salt = SaltString::encode_b64(&bytes)?;
  Ok(Argon2::default().hash_password(password.as_bytes(), &salt)?.to_string())
}

/// Whether `password` matches the stored PHC string. Malformed
/// stored hashes answer `false`, never an error.
fn verify_password(password: &str, stored: &str) -> bool {
  let Ok(hash) = PasswordHash::new(stored) else {
    return false;
  };
  Argon2::default().verify_password(password.as_bytes(), &hash).is_ok()
}

/// A real Argon2id hash of a throwaway password, computed once per
/// process so unknown-email verifications cost the same as real ones.
fn dummy_hash() -> String {
  static DUMMY: OnceLock<String> = OnceLock::new();
  DUMMY
    .get_or_init(|| {
      let salt =
        SaltString::encode_b64(b"dummy-salt-bytes").expect("fixed dummy salt is valid");
      Argon2::default()
        .hash_password(b"not a real vault password", &salt)
        .map_or_else(|_| String::new(), |hash| hash.to_string())
    })
    .clone()
}

#[cfg(test)]
mod tests {
  use super::*;

  fn store(tag: &str) -> CredentialStore {
    let directory = std::env::temp_dir().join(format!("sot-credentials-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("temporary credential directory");
    CredentialStore::at(directory.join("credentials.json"))
  }

  #[test]
  fn set_and_verify_round_trip_with_normalized_email() {
    let store = store("roundtrip");
    let record = store
      .set("invite-1", "  Alex@Example.COM ", "correct horse battery")
      .expect("set");
    assert_eq!(record.email, "alex@example.com");
    assert_eq!(record.invite_id, "invite-1");
    assert_eq!(
      store.verify("alex@example.com", "correct horse battery").as_deref(),
      Some("invite-1")
    );
    assert_eq!(
      store.verify("ALEX@EXAMPLE.COM", "correct horse battery").as_deref(),
      Some("invite-1")
    );
    assert_eq!(store.verify("alex@example.com", "wrong password"), None);
    assert_eq!(store.verify("nobody@example.com", "correct horse battery"), None);
    assert_eq!(store.email_for_invite("invite-1").as_deref(), Some("alex@example.com"));
    assert!(!store.email_available("alex@example.com"));
    assert!(store.email_available("other@example.com"));
  }

  #[test]
  fn registration_rejects_duplicates_weak_passwords_and_bad_emails() {
    let store = store("reject");
    store.set("invite-1", "a@b.co", "password-1").expect("set");
    assert!(matches!(
      store.set("invite-2", "A@B.CO", "password-2"),
      Err(CredentialError::EmailTaken)
    ));
    assert!(matches!(
      store.set("invite-2", "fresh@example.com", "short"),
      Err(CredentialError::WeakPassword)
    ));
    for bad in ["no-at-sign", "a@nodot", "a@@b.co", "@b.co", "a@.co", "a b@c.co"] {
      assert!(
        matches!(
          store.set("invite-2", bad, "password-2"),
          Err(CredentialError::InvalidEmail)
        ),
        "{bad}"
      );
      assert_eq!(normalize_email(bad), None, "{bad}");
    }
  }

  #[test]
  fn revoke_by_invite_removes_the_credential() {
    let store = store("revoke");
    store.set("invite-1", "a@b.co", "password-1").expect("set");
    store.set("invite-2", "c@d.co", "password-2").expect("set");
    assert_eq!(store.revoke_by_invite("invite-1").expect("revoke"), 1);
    assert_eq!(store.revoke_by_invite("invite-1").expect("revoke again"), 0);
    assert_eq!(store.verify("a@b.co", "password-1"), None);
    assert_eq!(store.verify("c@d.co", "password-2").as_deref(), Some("invite-2"));
  }

  #[test]
  fn corrupt_store_verifies_nothing() {
    let directory = std::env::temp_dir().join(format!("sot-credentials-{}-corrupt", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("temporary credential directory");
    let path = directory.join("credentials.json");
    std::fs::write(&path, "not json").expect("write corrupt store");
    let store = CredentialStore::at(path);
    assert_eq!(store.verify("a@b.co", "password-1"), None);
    assert!(store.list().is_err());
    assert!(!store.email_available("a@b.co"));
  }

  #[test]
  fn writes_are_atomic_and_private() {
    let store = store("atomic");
    store.set("invite-1", "a@b.co", "password-1").expect("set");
    #[cfg(unix)]
    {
      use std::os::unix::fs::PermissionsExt;
      let mode = std::fs::metadata(&store.path).expect("metadata").permissions().mode();
      assert_eq!(mode & 0o777, 0o600, "credential file mode {mode:o}");
    }
    // The stored file carries only the Argon2id PHC string, never
    // the plaintext password.
    let text = std::fs::read_to_string(&store.path).expect("read store");
    assert!(text.contains("$argon2id$"), "{text}");
    assert!(!text.contains("password-1"), "{text}");
  }
}
