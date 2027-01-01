//! §8 proposal records: the durable index over per-proposal Git
//! branches.
//!
//! The proposal *content* lives in a worktree commit on branch
//! `proposals/<id>` outside the canonical checkout; this store
//! records who proposed what, against which base, and how the
//! owner decided. Records are idempotent: resubmitting with the
//! same (agent, idempotency key) returns the existing record
//! instead of minting a duplicate.

#[allow(unused_imports)]
use crate::__internal::prelude::*;
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
use {
  crate::{
    Visibility,
    tokens::{
      TokenError,
      now_unix,
      random_hex,
    },
  },
  serde::{
    Deserialize,
    Serialize,
  },
  std::path::PathBuf,
};

/// Version stamp every proposal file carries.
const STORE_VERSION: u32 = 1;

/// Whether a proposal creates its target file or edits it.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProposalOperation {
  /// The target did not exist at the base commit.
  Create,
  /// The target existed; `prior_blob` pins the base content.
  Edit,
}

impl ProposalOperation {
  /// The stable spelling shown by the CLI and stored on disk.
  #[must_use]
  pub const fn label(self) -> &'static str {
    match self {
      Self::Create => "create",
      Self::Edit => "edit",
    }
  }
}

/// Where a proposal sits in the owner-reviewed lifecycle.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum ProposalStatus {
  /// Awaiting the owner's decision.
  Pending,
  /// Owner-approved and cherry-picked onto the canonical branch.
  Approved,
  /// Owner-rejected; canonical vault untouched.
  Rejected,
  /// Too old to merge safely; canonical vault untouched.
  Expired,
}

impl ProposalStatus {
  /// The stable spelling shown by the CLI and stored on disk.
  #[must_use]
  pub const fn label(self) -> &'static str {
    match self {
      Self::Pending => "pending",
      Self::Approved => "approved",
      Self::Rejected => "rejected",
      Self::Expired => "expired",
    }
  }
}

/// Failure modes of the proposal record store.
#[derive(Debug, thiserror::Error)]
pub enum ProposalStoreError {
  /// The proposal file exists but could not be read.
  #[error("proposal store could not be read: {0}")]
  Read(#[source] std::io::Error),
  /// The proposal file could not be written.
  #[error("proposal store could not be written: {0}")]
  Write(#[source] std::io::Error),
  /// The proposal file exists but is not a store this build understands.
  #[error("proposal store is corrupt: {0}")]
  Corrupt(String),
  /// The operating-system entropy source was unavailable.
  #[error("entropy source unavailable: {0}")]
  Random(#[from] TokenError),
}

/// One proposal as operators see it.
#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub struct ProposalRecord {
  /// Public proposal id (also the `proposals/<id>` branch suffix).
  pub id: String,
  /// Authenticated agent that submitted it.
  pub agent_id: String,
  /// Agent label at submission time.
  pub agent_name: String,
  /// Create or edit.
  pub operation: ProposalOperation,
  /// Vault-relative target (`internal/memory/facts/x.md`).
  pub target_path: String,
  /// Declared visibility (top-level directory).
  pub visibility: Visibility,
  /// Area (second path level).
  pub area: String,
  /// Canonical commit the proposal was prepared against.
  pub base_commit: String,
  /// Blob hash of the target at the base commit (edits only).
  pub prior_blob: Option<String>,
  /// Caller-supplied idempotency key, when given.
  pub idempotency_key: Option<String>,
  /// Agent-supplied session label, for the commit trailer.
  pub session_label: Option<String>,
  /// Agent-supplied task label, for the commit trailer.
  pub task_label: Option<String>,
  /// Lifecycle state.
  pub status: ProposalStatus,
  /// Unix seconds of submission.
  pub created: u64,
  /// Unix seconds of the owner decision.
  pub decided_at: Option<u64>,
  /// Canonical commit the approval landed as.
  pub decision_commit: Option<String>,
}

/// The fields a submission contributes; the store assigns the id,
/// creation time, and initial status.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct NewProposal {
  /// Authenticated agent id.
  pub agent_id: String,
  /// Agent label at submission time.
  pub agent_name: String,
  /// Create or edit.
  pub operation: ProposalOperation,
  /// Vault-relative target path.
  pub target_path: String,
  /// Declared visibility.
  pub visibility: Visibility,
  /// Area.
  pub area: String,
  /// Canonical commit the proposal was prepared against.
  pub base_commit: String,
  /// Blob hash of the target at the base commit (edits only).
  pub prior_blob: Option<String>,
  /// Caller-supplied idempotency key, when given.
  pub idempotency_key: Option<String>,
  /// Agent-supplied session label.
  pub session_label: Option<String>,
  /// Agent-supplied task label.
  pub task_label: Option<String>,
}

/// The outcome of inserting a proposal record.
#[derive(Clone, Debug, Eq, PartialEq)]
pub enum InsertOutcome {
  /// A fresh record was stored.
  Created(ProposalRecord),
  /// The (agent, idempotency key) already produced this record;
  /// the caller must discard whatever it prepared for the retry.
  Existing(ProposalRecord),
}

/// On-disk shape: a versioned list of proposal records.
#[derive(Deserialize, Serialize)]
struct ProposalFile {
  version: u32,
  proposals: Vec<StoredProposal>,
}

/// One proposal as it is written to disk.
#[derive(Clone, Deserialize, Serialize)]
struct StoredProposal {
  id: String,
  agent_id: String,
  agent_name: String,
  operation: ProposalOperation,
  target_path: String,
  visibility: Visibility,
  area: String,
  base_commit: String,
  prior_blob: Option<String>,
  #[serde(default)]
  idempotency_key: Option<String>,
  #[serde(default)]
  session_label: Option<String>,
  #[serde(default)]
  task_label: Option<String>,
  status: ProposalStatus,
  created: u64,
  #[serde(default)]
  decided_at: Option<u64>,
  #[serde(default)]
  decision_commit: Option<String>,
}

impl StoredProposal {
  fn into_record(self) -> ProposalRecord {
    ProposalRecord {
      id: self.id,
      agent_id: self.agent_id,
      agent_name: self.agent_name,
      operation: self.operation,
      target_path: self.target_path,
      visibility: self.visibility,
      area: self.area,
      base_commit: self.base_commit,
      prior_blob: self.prior_blob,
      idempotency_key: self.idempotency_key,
      session_label: self.session_label,
      task_label: self.task_label,
      status: self.status,
      created: self.created,
      decided_at: self.decided_at,
      decision_commit: self.decision_commit,
    }
  }

  fn from_new(id: String, new: &NewProposal) -> Self {
    Self {
      id,
      agent_id: new.agent_id.clone(),
      agent_name: new.agent_name.clone(),
      operation: new.operation,
      target_path: new.target_path.clone(),
      visibility: new.visibility,
      area: new.area.clone(),
      base_commit: new.base_commit.clone(),
      prior_blob: new.prior_blob.clone(),
      idempotency_key: new.idempotency_key.clone(),
      session_label: new.session_label.clone(),
      task_label: new.task_label.clone(),
      status: ProposalStatus::Pending,
      created: now_unix(),
      decided_at: None,
      decision_commit: None,
    }
  }
}

impl Default for ProposalFile {
  fn default() -> Self {
    Self {
      version: STORE_VERSION,
      proposals: Vec::new(),
    }
  }
}

/// The §8 proposal store: insert (idempotently), find, list, and
/// record decisions — one `0600` JSON file beside the other stores.
#[derive(Clone, Debug)]
pub struct ProposalStore {
  path: PathBuf,
}

impl ProposalStore {
  /// Opens the store at `path`, creating it on first write.
  #[must_use]
  pub const fn at(path: PathBuf) -> Self {
    Self { path }
  }

  /// Mints a fresh proposal id (16 hex chars), for the branch and
  /// worktree the service prepares before inserting the record.
  ///
  /// # Errors
  ///
  /// Returns an error when the entropy source is unavailable.
  pub fn new_id() -> Result<String, ProposalStoreError> {
    Ok(random_hex(8)?)
  }

  /// Looks up a proposal by its (agent, idempotency key) pair.
  ///
  /// # Errors
  ///
  /// Returns an error when the store cannot be read or is corrupt.
  pub fn find_by_idempotency(&self, agent_id: &str, key: &str) -> Result<Option<ProposalRecord>, ProposalStoreError> {
    Ok(
      self
        .read()?
        .proposals
        .into_iter()
        .find(|stored| stored.agent_id == agent_id && stored.idempotency_key.as_deref() == Some(key))
        .map(StoredProposal::into_record),
    )
  }

  /// Stores a prepared proposal under `id`. A retry carrying the
  /// same (agent, idempotency key) answers
  /// [`InsertOutcome::Existing`] with the first record instead of
  /// storing a duplicate.
  ///
  /// # Errors
  ///
  /// Returns an error when the store cannot be read or written, is
  /// corrupt, or the entropy source is unavailable.
  pub fn insert(&self, id: String, new: &NewProposal) -> Result<InsertOutcome, ProposalStoreError> {
    let mut file = self.read()?;
    if let Some(key) = &new.idempotency_key
      && let Some(existing) = file
        .proposals
        .iter()
        .find(|stored| stored.agent_id == new.agent_id && stored.idempotency_key.as_ref() == Some(key))
        .cloned()
    {
      return Ok(InsertOutcome::Existing(existing.into_record()));
    }
    let stored = StoredProposal::from_new(id, new);
    let record = stored.clone().into_record();
    file.proposals.push(stored);
    self.write(&file)?;
    Ok(InsertOutcome::Created(record))
  }

  /// Finds one proposal by id.
  ///
  /// # Errors
  ///
  /// Returns an error when the store cannot be read or is corrupt.
  pub fn get(&self, id: &str) -> Result<Option<ProposalRecord>, ProposalStoreError> {
    Ok(
      self
        .read()?
        .proposals
        .into_iter()
        .find(|stored| stored.id == id)
        .map(StoredProposal::into_record),
    )
  }

  /// Lists every recorded proposal, oldest first.
  ///
  /// # Errors
  ///
  /// Returns an error when the store cannot be read or is corrupt.
  pub fn list(&self) -> Result<Vec<ProposalRecord>, ProposalStoreError> {
    Ok(
      self
        .read()?
        .proposals
        .into_iter()
        .map(StoredProposal::into_record)
        .collect(),
    )
  }

  /// Rewrites one record in place (status transitions). Answers
  /// whether the id existed.
  ///
  /// # Errors
  ///
  /// Returns an error when the store cannot be read or written, or
  /// is corrupt.
  pub fn update(&self, record: &ProposalRecord) -> Result<bool, ProposalStoreError> {
    let mut file = self.read()?;
    let Some(stored) = file.proposals.iter_mut().find(|stored| stored.id == record.id) else {
      return Ok(false);
    };
    stored.status = record.status;
    stored.decided_at = record.decided_at;
    stored.decision_commit.clone_from(&record.decision_commit);
    self.write(&file)?;
    Ok(true)
  }

  fn read(&self) -> Result<ProposalFile, ProposalStoreError> {
    let text = match std::fs::read_to_string(&self.path) {
      Ok(text) => text,
      Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(ProposalFile::default()),
      Err(error) => return Err(ProposalStoreError::Read(error)),
    };
    let file: ProposalFile =
      serde_json::from_str(&text).map_err(|error| ProposalStoreError::Corrupt(error.to_string()))?;
    if file.version != STORE_VERSION {
      return Err(ProposalStoreError::Corrupt(format!(
        "unsupported version {}",
        file.version
      )));
    }
    Ok(file)
  }

  fn write(&self, file: &ProposalFile) -> Result<(), ProposalStoreError> {
    if let Some(parent) = self.path.parent()
      && !parent.as_os_str().is_empty()
    {
      std::fs::create_dir_all(parent).map_err(ProposalStoreError::Write)?;
    }
    let mut name = self
      .path
      .file_name()
      .unwrap_or_else(|| std::ffi::OsStr::new("proposals"))
      .to_os_string();
    name.push(".tmp");
    let temporary = self.path.with_file_name(name);
    let _ = std::fs::remove_file(&temporary);
    let mut options = std::fs::OpenOptions::new();
    options.write(true).create(true).truncate(true);
    #[cfg(unix)]
    options.mode(0o600);
    let text = serde_json::to_string_pretty(file).expect("proposal files serialize");
    {
      let mut handle = options.open(&temporary).map_err(ProposalStoreError::Write)?;
      std::io::Write::write_all(&mut handle, text.as_bytes()).map_err(ProposalStoreError::Write)?;
    }
    std::fs::rename(&temporary, &self.path).map_err(ProposalStoreError::Write)?;
    Ok(())
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  fn store(tag: &str) -> ProposalStore {
    let directory = std::env::temp_dir().join(format!("vault-proposals-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("temporary proposal directory");
    ProposalStore::at(directory.join("proposals.json"))
  }

  fn proposal(key: Option<&str>) -> NewProposal {
    NewProposal {
      agent_id: "agent-1".to_owned(),
      agent_name: "researcher".to_owned(),
      operation: ProposalOperation::Create,
      target_path: "internal/memory/facts/x.md".to_owned(),
      visibility: Visibility::Internal,
      area: "memory".to_owned(),
      base_commit: "abc123".to_owned(),
      prior_blob: None,
      idempotency_key: key.map(str::to_owned),
      session_label: Some("s-1".to_owned()),
      task_label: None,
    }
  }

  #[test]
  fn insert_get_list_and_update_round_trip() {
    let store = store("roundtrip");
    let id = ProposalStore::new_id().expect("id");
    let InsertOutcome::Created(record) = store.insert(id.clone(), &proposal(None)).expect("insert") else {
      panic!("expected created");
    };
    assert_eq!(record.id, id);
    assert_eq!(record.status, ProposalStatus::Pending);
    assert_eq!(record.operation.label(), "create");
    assert_eq!(
      store.get(&id).expect("get").expect("present").target_path,
      "internal/memory/facts/x.md"
    );

    let mut decided = record;
    decided.status = ProposalStatus::Approved;
    decided.decided_at = Some(42);
    decided.decision_commit = Some("def456".to_owned());
    assert!(store.update(&decided).expect("update"));
    let stored = store.get(&id).expect("get again").expect("present");
    assert_eq!(stored.status, ProposalStatus::Approved);
    assert_eq!(stored.status.label(), "approved");
    assert_eq!(stored.decided_at, Some(42));
    assert_eq!(stored.decision_commit.as_deref(), Some("def456"));
    assert!(
      !store
        .update(&ProposalRecord {
          id: "missing".to_owned(),
          ..decided
        })
        .expect("update missing")
    );
    assert_eq!(store.list().expect("list").len(), 1);
  }

  #[test]
  fn idempotent_retry_returns_the_first_record() {
    let store = store("idempotent");
    let first = ProposalStore::new_id().expect("id");
    let InsertOutcome::Created(created) = store.insert(first.clone(), &proposal(Some("k-1"))).expect("insert") else {
      panic!("expected created");
    };
    let retry_id = ProposalStore::new_id().expect("retry id");
    let InsertOutcome::Existing(existing) = store.insert(retry_id, &proposal(Some("k-1"))).expect("retry insert")
    else {
      panic!("expected existing");
    };
    assert_eq!(existing.id, created.id);
    assert_eq!(existing.id, first);
    assert_eq!(store.list().expect("list").len(), 1);
    assert_eq!(
      store
        .find_by_idempotency("agent-1", "k-1")
        .expect("find")
        .expect("present")
        .id,
      first
    );
    assert_eq!(store.find_by_idempotency("agent-1", "other").expect("find"), None);
    assert_eq!(store.find_by_idempotency("agent-2", "k-1").expect("find"), None);
  }

  #[test]
  fn corrupt_store_reads_as_error() {
    let directory = std::env::temp_dir().join(format!("vault-proposals-{}-corrupt", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    std::fs::create_dir_all(&directory).expect("temporary proposal directory");
    let path = directory.join("proposals.json");
    std::fs::write(&path, "not json").expect("write corrupt store");
    let store = ProposalStore::at(path);
    assert!(store.list().is_err());
    assert!(store.get("x").is_err());
  }
}
