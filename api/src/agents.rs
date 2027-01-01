//! Server-issued agent identities for the §8 write path.
//!
//! An agent is a named, revocable credential with an explicit mode
//! and allowlists for visibility and area. The caller-supplied name
//! is never authentication — possession of the minted secret is.
//! Authorization is deny-by-default: an omitted or unmatched
//! dimension denies the operation, and no agent mode may merge its
//! own proposal into the canonical vault (the owner approves;
//! policy-merge rules are a later, separately reviewed step).

#[allow(unused_imports)]
use crate::__internal::prelude::*;
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
use {
  crate::{
    Visibility,
    tokens::{
      TokenError,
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

/// Version stamp every agent file carries.
const STORE_VERSION: u32 = 1;

/// Areas an agent may be scoped to (the vault layout's second level).
pub const AGENT_AREAS: [&str; 3] = ["memory", "rules", "skills"];

/// How much an agent identity may do (§8 modes table).
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum AgentMode {
  /// Read within its scopes; submits nothing.
  ReadOnly,
  /// Reads and submits proposals; never merges.
  ProposeOnly,
  /// Reserved for narrow owner-approved auto-merge rules. Denied
  /// every merge in this build (see the module docs).
  PolicyMerge,
}

impl AgentMode {
  /// Parses a CLI/config spelling (`read-only`, `propose-only`,
  /// `policy-merge`), case-insensitively.
  #[must_use]
  pub fn parse(raw: &str) -> Option<Self> {
    match raw.trim().to_lowercase().as_str() {
      "read-only" | "readonly" => Some(Self::ReadOnly),
      "propose-only" | "proposeonly" => Some(Self::ProposeOnly),
      "policy-merge" | "policymerge" => Some(Self::PolicyMerge),
      _ => None,
    }
  }

  /// The stable spelling shown by the CLI and stored on disk.
  #[must_use]
  pub const fn label(self) -> &'static str {
    match self {
      Self::ReadOnly => "read-only",
      Self::ProposeOnly => "propose-only",
      Self::PolicyMerge => "policy-merge",
    }
  }
}

/// Failure modes of the agent store.
#[derive(Debug, thiserror::Error)]
pub enum AgentError {
  /// The agent file exists but could not be read.
  #[error("agent store could not be read: {0}")]
  Read(#[source] std::io::Error),
  /// The agent file could not be written.
  #[error("agent store could not be written: {0}")]
  Write(#[source] std::io::Error),
  /// The agent file exists but is not a store this build understands.
  #[error("agent store is corrupt: {0}")]
  Corrupt(String),
  /// The operating-system entropy source was unavailable.
  #[error("entropy source unavailable: {0}")]
  Random(#[from] TokenError),
  /// The agent name was empty.
  #[error("agent name must not be empty")]
  EmptyName,
  /// An area outside the vault layout was requested.
  #[error("unknown area `{0}` (expected memory, rules, or skills)")]
  UnknownArea(String),
  /// An agent without any visibility or area scope can do nothing;
  /// refuse to mint a useless credential.
  #[error("an agent needs at least one visibility and one area")]
  EmptyScopes,
}

/// A registered agent as operators see it (never the secret).
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct AgentRecord {
  /// Public agent id (the `v1.<id>.<secret>` middle segment).
  pub id: String,
  /// Human label ("researcher").
  pub name: String,
  /// What the identity may do.
  pub mode: AgentMode,
  /// Visibility bands the identity may touch.
  pub visibilities: Vec<Visibility>,
  /// Areas the identity may touch.
  pub areas: Vec<String>,
  /// Unix seconds of registration.
  pub created: u64,
  /// Whether the credential has been revoked.
  pub revoked: bool,
}

/// A freshly minted agent credential; the secret shows exactly once.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct MintedAgent {
  /// Public agent id.
  pub id: String,
  /// The `v1.<id>.<secret>` opaque to present on later calls.
  pub secret_opaque: String,
  /// Human label.
  pub name: String,
  /// Mode granted.
  pub mode: AgentMode,
}

/// An authenticated agent, as authorization checks see it.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct AgentIdentity {
  /// Public agent id.
  pub id: String,
  /// Human label.
  pub name: String,
  /// Mode granted.
  pub mode: AgentMode,
  /// Visibility bands allowed.
  pub visibilities: Vec<Visibility>,
  /// Areas allowed.
  pub areas: Vec<String>,
}

impl AgentIdentity {
  /// Whether this identity may submit a proposal for `visibility`
  /// in `area`. Deny-by-default: read-only agents submit nothing,
  /// and every dimension must explicitly allowlist the request.
  #[must_use]
  pub fn may_propose(&self, visibility: Visibility, area: &str) -> bool {
    self.mode != AgentMode::ReadOnly
      && self.visibilities.contains(&visibility)
      && self.areas.iter().any(|allowed| allowed == area)
  }

  /// Whether this identity may merge a proposal itself. No agent
  /// mode may in this build — merging is the owner's explicit
  /// approval (policy-merge rules arrive later, separately
  /// reviewed). Kept as the single deny-by-default check every
  /// interface consults.
  #[must_use]
  pub const fn may_merge(&self) -> bool {
    false
  }
}

impl From<&AgentRecord> for AgentIdentity {
  fn from(record: &AgentRecord) -> Self {
    Self {
      id: record.id.clone(),
      name: record.name.clone(),
      mode: record.mode,
      visibilities: record.visibilities.clone(),
      areas: record.areas.clone(),
    }
  }
}

/// On-disk shape: a versioned list of registered agents.
#[derive(Deserialize, Serialize)]
struct AgentFile {
  version: u32,
  agents: Vec<StoredAgent>,
}

/// One agent as it is written to disk.
#[derive(Clone, Deserialize, Serialize)]
struct StoredAgent {
  id: String,
  name: String,
  mode: AgentMode,
  visibilities: Vec<Visibility>,
  areas: Vec<String>,
  secret_hash: String,
  created: u64,
  #[serde(default)]
  revoked: bool,
}

impl StoredAgent {
  fn into_record(self) -> AgentRecord {
    AgentRecord {
      id: self.id,
      name: self.name,
      mode: self.mode,
      visibilities: self.visibilities,
      areas: self.areas,
      created: self.created,
      revoked: self.revoked,
    }
  }
}

impl Default for AgentFile {
  fn default() -> Self {
    Self {
      version: STORE_VERSION,
      agents: Vec::new(),
    }
  }
}

/// The §8 agent store: register, authenticate, list, revoke — one
/// `0600` JSON file beside the token and invite stores.
#[derive(Clone, Debug)]
pub struct AgentStore {
  path: PathBuf,
}

impl AgentStore {
  /// Opens the store at `path`, creating it on first write.
  #[must_use]
  pub const fn at(path: PathBuf) -> Self {
    Self { path }
  }

  /// Registers an agent and mints its secret (shown once). Areas
  /// must come from [`AGENT_AREAS`]; both scope lists must be
  /// non-empty after deduplication.
  ///
  /// # Errors
  ///
  /// [`AgentError::EmptyName`], [`AgentError::UnknownArea`],
  /// [`AgentError::EmptyScopes`], entropy failures, and store
  /// read/write/corruption failures.
  pub fn create(
    &self,
    name: &str,
    mode: AgentMode,
    visibilities: Vec<Visibility>,
    areas: Vec<String>,
  ) -> Result<MintedAgent, AgentError> {
    let name = name.trim();
    if name.is_empty() {
      return Err(AgentError::EmptyName);
    }
    for area in &areas {
      if !AGENT_AREAS.contains(&area.as_str()) {
        return Err(AgentError::UnknownArea(area.clone()));
      }
    }
    let mut visibilities = visibilities;
    visibilities.sort();
    visibilities.dedup();
    let mut areas = areas;
    areas.sort();
    areas.dedup();
    if visibilities.is_empty() || areas.is_empty() {
      return Err(AgentError::EmptyScopes);
    }
    let id = random_hex(8)?;
    let secret = random_hex(24)?;
    let mut file = self.read()?;
    file.agents.push(StoredAgent {
      id: id.clone(),
      name: name.to_owned(),
      mode,
      visibilities,
      areas,
      secret_hash: hex_digest(secret.as_bytes()),
      created: now_unix(),
      revoked: false,
    });
    self.write(&file)?;
    let secret_opaque = format!("v1.{id}.{secret}");
    Ok(MintedAgent {
      id,
      secret_opaque,
      name: name.to_owned(),
      mode,
    })
  }

  /// Authenticates a minted secret. Revoked, unknown, and malformed
  /// secrets are all `None` — indistinguishable by design.
  #[must_use]
  pub fn authenticate(&self, opaque: &str) -> Option<AgentIdentity> {
    let (id, secret) = split_opaque(opaque)?;
    let file = self.read().ok()?;
    let stored = file.agents.into_iter().find(|agent| agent.id == id)?;
    if stored.revoked || hex_digest(secret.as_bytes()) != stored.secret_hash {
      return None;
    }
    Some(AgentIdentity {
      id: stored.id,
      name: stored.name,
      mode: stored.mode,
      visibilities: stored.visibilities,
      areas: stored.areas,
    })
  }

  /// Lists every registered agent, revoked ones included.
  ///
  /// # Errors
  ///
  /// Returns an error when the store cannot be read or is corrupt.
  pub fn list(&self) -> Result<Vec<AgentRecord>, AgentError> {
    Ok(self.read()?.agents.into_iter().map(StoredAgent::into_record).collect())
  }

  /// Revokes one agent by public id; its secret stops
  /// authenticating immediately. Answers whether the id existed.
  ///
  /// # Errors
  ///
  /// Returns an error when the store cannot be read or written, or
  /// is corrupt.
  pub fn revoke(&self, id: &str) -> Result<bool, AgentError> {
    let mut file = self.read()?;
    let Some(agent) = file.agents.iter_mut().find(|agent| agent.id == id) else {
      return Ok(false);
    };
    agent.revoked = true;
    self.write(&file)?;
    Ok(true)
  }

  fn read(&self) -> Result<AgentFile, AgentError> {
    let text = match std::fs::read_to_string(&self.path) {
      Ok(text) => text,
      Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(AgentFile::default()),
      Err(error) => return Err(AgentError::Read(error)),
    };
    let file: AgentFile = serde_json::from_str(&text).map_err(|error| AgentError::Corrupt(error.to_string()))?;
    if file.version != STORE_VERSION {
      return Err(AgentError::Corrupt(format!("unsupported version {}", file.version)));
    }
    Ok(file)
  }

  fn write(&self, file: &AgentFile) -> Result<(), AgentError> {
    if let Some(parent) = self.path.parent()
      && !parent.as_os_str().is_empty()
    {
      std::fs::create_dir_all(parent).map_err(AgentError::Write)?;
    }
    let mut name = self
      .path
      .file_name()
      .unwrap_or_else(|| std::ffi::OsStr::new("agents"))
      .to_os_string();
    name.push(".tmp");
    let temporary = self.path.with_file_name(name);
    let _ = std::fs::remove_file(&temporary);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    options.mode(0o600);
    let text = serde_json::to_string_pretty(file).expect("agent files serialize");
    {
      let mut handle = options.open(&temporary).map_err(AgentError::Write)?;
      std::io::Write::write_all(&mut handle, text.as_bytes()).map_err(AgentError::Write)?;
    }
    std::fs::rename(&temporary, &self.path).map_err(AgentError::Write)?;
    Ok(())
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn store(tag: &str) -> AgentStore {
    let directory = std::env::temp_dir().join(format!("vault-agents-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("temporary agent directory");
    AgentStore::at(directory.join("agents.json"))
  }

  fn scopes() -> (Vec<Visibility>, Vec<String>) {
    (vec![Visibility::Internal], vec!["memory".to_owned()])
  }

  #[test]
  fn mint_authenticate_and_revoke_round_trip() {
    let (visibilities, areas) = scopes();
    let store = store("roundtrip");
    let minted = store
      .create("researcher", AgentMode::ProposeOnly, visibilities, areas)
      .expect("create");
    assert!(minted.secret_opaque.starts_with(&format!("v1.{}.", minted.id)));
    let identity = store.authenticate(&minted.secret_opaque).expect("authenticate");
    assert_eq!(identity.name, "researcher");
    assert_eq!(identity.mode, AgentMode::ProposeOnly);
    assert!(identity.may_propose(Visibility::Internal, "memory"));
    assert!(!identity.may_propose(Visibility::Public, "memory"));
    assert!(!identity.may_propose(Visibility::Internal, "rules"));
    assert!(!identity.may_merge());

    assert_eq!(store.authenticate("v1.nope.nope"), None);
    assert_eq!(store.authenticate("garbage"), None);
    assert!(store.revoke(&minted.id).expect("revoke"));
    assert_eq!(store.authenticate(&minted.secret_opaque), None);
    assert!(!store.revoke("missing").expect("revoke missing"));
    let records = store.list().expect("list");
    assert_eq!(records.len(), 1);
    assert!(records[0].revoked);
  }

  #[test]
  fn authorization_is_deny_by_default() {
    let (visibilities, areas) = scopes();
    let store = store("deny");
    for mode in [AgentMode::ReadOnly, AgentMode::ProposeOnly, AgentMode::PolicyMerge] {
      let minted = store
        .create("agent", mode, visibilities.clone(), areas.clone())
        .expect("create");
      let identity = store.authenticate(&minted.secret_opaque).expect("authenticate");
      // No mode merges in this build; read-only does not even propose.
      assert!(!identity.may_merge(), "{mode:?}");
      assert_eq!(
        identity.may_propose(Visibility::Internal, "memory"),
        mode != AgentMode::ReadOnly,
        "{mode:?}"
      );
      assert!(!identity.may_propose(Visibility::Private, "memory"), "{mode:?}");
      assert!(!identity.may_propose(Visibility::Internal, "skills"), "{mode:?}");
      assert!(!identity.may_propose(Visibility::Internal, ""), "{mode:?}");
    }
  }

  #[test]
  fn registration_rejects_empty_scopes_names_and_areas() {
    let (visibilities, areas) = scopes();
    let store = store("reject");
    assert!(matches!(
      store.create("  ", AgentMode::ProposeOnly, visibilities.clone(), areas.clone()),
      Err(AgentError::EmptyName)
    ));
    assert!(matches!(
      store.create("a", AgentMode::ProposeOnly, Vec::new(), areas),
      Err(AgentError::EmptyScopes)
    ));
    assert!(matches!(
      store.create("a", AgentMode::ProposeOnly, visibilities, Vec::new()),
      Err(AgentError::EmptyScopes)
    ));
    assert!(matches!(
      store.create("a", AgentMode::ProposeOnly, scopes().0, vec!["notes".to_owned()]),
      Err(AgentError::UnknownArea(_))
    ));
  }

  #[test]
  fn mode_spellings_parse_and_label() {
    assert_eq!(AgentMode::parse("read-only"), Some(AgentMode::ReadOnly));
    assert_eq!(AgentMode::parse(" Propose-Only "), Some(AgentMode::ProposeOnly));
    assert_eq!(AgentMode::parse("policy-merge"), Some(AgentMode::PolicyMerge));
    assert_eq!(AgentMode::parse("admin"), None);
    assert_eq!(AgentMode::ReadOnly.label(), "read-only");
    assert_eq!(AgentMode::ProposeOnly.label(), "propose-only");
    assert_eq!(AgentMode::PolicyMerge.label(), "policy-merge");
  }

  #[test]
  fn writes_are_private_and_secret_free() {
    let (visibilities, areas) = scopes();
    let store = store("atomic");
    let minted = store
      .create("researcher", AgentMode::ProposeOnly, visibilities, areas)
      .expect("create");
    #[cfg(unix)]
    {
      use std::os::unix::fs::PermissionsExt;
      let mode = std::fs::metadata(&store.path).expect("metadata").permissions().mode();
      assert_eq!(mode & 0o777, 0o600, "agent file mode {mode:o}");
    }
    let text = std::fs::read_to_string(&store.path).expect("read store");
    let secret = minted.secret_opaque.rsplit('.').next().expect("secret segment");
    assert!(!text.contains(secret), "plaintext secret in store: {text}");
  }
}
