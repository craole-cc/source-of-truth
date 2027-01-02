//! The §8 proposal service: agents prepare changes in dedicated
//! worktrees on `proposals/<id>` branches; the canonical checkout
//! stays byte-identical until the owner approves, when the single
//! proposal commit is cherry-picked under the agent identity with stable
//! trailers. The same service backs the CLI today and MCP/HTTP
//! later; interfaces never implement their own policy.

#[allow(unused_imports)]
use crate::__internal::prelude::*;
use {
  api::{
    Visibility,
    agents::{
      AGENT_AREAS,
      AgentIdentity,
      AgentMode,
    },
    proposals::{
      InsertOutcome,
      NewProposal,
      ProposalOperation,
      ProposalRecord,
      ProposalStatus,
      ProposalStore,
    },
  },
  std::{
    ffi::OsString,
    fmt::Write as _,
    path::{
      Component,
      Path,
      PathBuf,
    },
    process::Command,
  },
};

/// One submission: typed content plus the requested target.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SubmitProposal {
  /// Full proposed file bytes (frontmatter + body).
  pub content: String,
  /// Vault-relative target path (`internal/memory/facts/x.md`).
  pub target_path: String,
  /// Optional idempotency key; retries return the first proposal.
  pub idempotency_key: Option<String>,
  /// Optional session label for the commit trailer.
  pub session_label: Option<String>,
  /// Optional task label for the commit trailer.
  pub task_label: Option<String>,
}

/// Failure modes of proposal submission and decision.
#[derive(Debug, thiserror::Error)]
pub enum ProposalError {
  /// A Git command failed; carries its stderr (first line joined).
  #[error("git failed: {0}")]
  Git(String),
  /// A filesystem operation failed.
  #[error("proposal workspace operation failed: {0}")]
  Io(#[from] std::io::Error),
  /// A backing store failed.
  #[error("proposal store failed: {0}")]
  Store(String),
  /// The authenticated agent may not do this.
  #[error("agent not authorized: {0}")]
  Unauthorized(String),
  /// The target path is not a safe vault-relative entry path.
  #[error("unsafe proposal target: {0}")]
  InvalidTarget(String),
  /// The proposal failed schema, privacy, or secret checks. The
  /// payload joins the diagnostics so CLI and web callers see the
  /// reasons, not just the headline.
  #[error("proposal validation failed: {0}")]
  Validation(String),
  /// The canonical vault moved under the proposal.
  #[error("proposal conflicts with the canonical vault: {0}")]
  Conflict(String),
  /// No such proposal.
  #[error("no such proposal: {0}")]
  NotFound(String),
  /// The proposal is not in a decidable state.
  #[error("proposal not decidable: {0}")]
  InvalidState(String),
  /// Another merge is holding the repository lock.
  #[error("another proposal merge is in progress")]
  Locked,
}

fn now_unix() -> u64 {
  std::time::SystemTime::now()
    .duration_since(std::time::UNIX_EPOCH)
    .map_or(0, |elapsed| elapsed.as_secs())
}

/// Runs `git` in `dir`, answering trimmed stdout or the stderr.
fn git(dir: &Path, args: &[OsString]) -> StdResult<String, ProposalError> {
  let output = Command::new("git")
    .arg("-C")
    .arg(dir)
    .args(args)
    .output()
    .map_err(ProposalError::Io)?;
  if output.status.success() {
    Ok(String::from_utf8_lossy(&output.stdout).trim().to_owned())
  } else {
    let stderr = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    let first = stderr.lines().next().unwrap_or("git command failed").to_owned();
    Err(ProposalError::Git(first))
  }
}

fn git_may_fail(dir: &Path, args: &[OsString]) -> Option<String> {
  git(dir, args).ok()
}

fn args(parts: &[&str]) -> Vec<OsString> {
  parts.iter().map(OsString::from).collect()
}

/// Normalizes and safety-checks a proposal target: a relative
/// `<visibility>/<area>/.../*.md` path with no traversal, returning
/// the declared visibility, the area, and the clean relative path.
fn safe_target(raw: &str) -> StdResult<(Visibility, String, PathBuf), ProposalError> {
  let path = Path::new(raw.trim());
  let mut clean = PathBuf::new();
  let mut parts: Vec<String> = Vec::new();
  for component in path.components() {
    match component {
      Component::Normal(part) => {
        parts.push(part.to_string_lossy().into_owned());
        clean.push(part);
      }
      Component::CurDir => {}
      _ => return Err(ProposalError::InvalidTarget(raw.to_owned())),
    }
  }
  if parts.len() < 3 || path.extension().is_none_or(|ext| ext != "md") {
    return Err(ProposalError::InvalidTarget(raw.to_owned()));
  }
  let visibility = match parts[0].as_str() {
    "private" => Visibility::Private,
    "internal" => Visibility::Internal,
    "public" => Visibility::Public,
    _ => return Err(ProposalError::InvalidTarget(raw.to_owned())),
  };
  let area = parts[1].clone();
  if !AGENT_AREAS.contains(&area.as_str()) {
    return Err(ProposalError::InvalidTarget(raw.to_owned()));
  }
  Ok((visibility, area, clean))
}

/// The slice-1 secret scan: well-known credential shapes are
/// rejected rather than stored, at any visibility. Diagnostics
/// never echo the matched content.
fn contains_secret_shape(content: &str) -> bool {
  const NEEDLES: [&str; 7] = ["-----BEGIN ", "AKIA", "ghp_", "github_pat_", "xoxb-", "xoxp-", "AIza"];
  NEEDLES.iter().any(|needle| content.contains(needle))
}

/// RAII repository lock for merges: one approval at a time.
struct MergeLock {
  path: PathBuf,
}

impl MergeLock {
  fn acquire(path: PathBuf) -> StdResult<Self, ProposalError> {
    if let Some(parent) = path.parent() {
      std::fs::create_dir_all(parent)?;
    }
    match std::fs::OpenOptions::new().write(true).create_new(true).open(&path) {
      Ok(_) => Ok(Self { path }),
      Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => Err(ProposalError::Locked),
      Err(error) => Err(ProposalError::Io(error)),
    }
  }
}

impl Drop for MergeLock {
  fn drop(&mut self) {
    let _ = std::fs::remove_file(&self.path);
  }
}

/// Prepares, validates, and decides §8 proposals against one vault
/// repository.
///
/// The worktree root for every proposal lives beside the
/// configuration (`proposal-worktrees/<id>`), outside the canonical
/// checkout.
#[derive(Clone, Debug)]
pub struct ProposalService {
  vault_root: PathBuf,
  config: Option<PathBuf>,
}

impl ProposalService {
  /// Binds the service to a vault checkout and its configuration.
  #[must_use]
  pub const fn new(vault_root: PathBuf, config: Option<PathBuf>) -> Self {
    Self { vault_root, config }
  }

  /// The vault's path relative to its Git worktree root (empty when
  /// the vault is the repository root). Deployed vaults usually sit
  /// in a subdirectory (`notes/`), so worktree writes, validation,
  /// and `HEAD:<path>` blob lookups must go through this prefix —
  /// operating on the worktree root would validate the whole
  /// repository and land files outside the vault.
  fn repo_prefix(&self) -> StdResult<PathBuf, ProposalError> {
    let top_level = git(&self.vault_root, &args(&["rev-parse", "--show-toplevel"]))?;
    let git_root = PathBuf::from(top_level).canonicalize()?;
    let vault = self.vault_root.canonicalize()?;
    vault.strip_prefix(&git_root).map(Path::to_path_buf).map_err(|_| {
      ProposalError::Store(format!(
        "vault {} is outside its git worktree {}",
        vault.display(),
        git_root.display()
      ))
    })
  }

  /// A vault-relative target path spelled from the worktree root.
  fn repo_target(&self, vault_relative: &str) -> StdResult<String, ProposalError> {
    Ok(self.repo_prefix()?.join(vault_relative).to_string_lossy().into_owned())
  }

  /// Submits a proposal for an authenticated agent: scope-checks
  /// the declared visibility and area, prepares the change in a
  /// dedicated worktree, validates it there, and commits it as
  /// the agent identity on `proposals/<id>`. The canonical checkout is
  /// never touched. Idempotent retries return the first record.
  ///
  /// # Errors
  ///
  /// Returns [`ProposalError::Unauthorized`] for out-of-scope
  /// agents, [`ProposalError::InvalidTarget`] for unsafe paths,
  /// [`ProposalError::Validation`] with diagnostics for schema,
  /// visibility, or secret failures, and store/Git failures.
  pub fn submit(&self, identity: &AgentIdentity, request: &SubmitProposal) -> StdResult<ProposalRecord, ProposalError> {
    if identity.mode == AgentMode::ReadOnly {
      return Err(ProposalError::Unauthorized(
        "read-only agents cannot submit proposals".to_owned(),
      ));
    }
    let store = self.store()?;
    if let Some(key) = &request.idempotency_key
      && let Some(existing) = store
        .find_by_idempotency(&identity.id, key)
        .map_err(|error| ProposalError::Store(error.to_string()))?
    {
      return Ok(existing);
    }
    let (visibility, area, relative) = safe_target(&request.target_path)?;
    let parsed =
      content::frontmatter::parse(&request.content).map_err(|error| ProposalError::Validation(error.to_string()))?;
    if parsed.visibility != visibility {
      return Err(ProposalError::Validation(format!(
        "frontmatter visibility {} does not match target directory {}",
        visibility_word(parsed.visibility),
        visibility_word(visibility)
      )));
    }
    if !identity.may_propose(visibility, &area) {
      return Err(ProposalError::Unauthorized(format!(
        "agent {} may not propose in {}/{area}",
        identity.name,
        visibility_word(visibility)
      )));
    }
    if contains_secret_shape(&request.content) {
      return Err(ProposalError::Validation(
        "content contains a credential-shaped secret; secrets are never stored".to_owned(),
      ));
    }
    let target_string = relative.to_string_lossy().into_owned();
    let base = git(&self.vault_root, &args(&["rev-parse", "HEAD"]))?;
    let repo_target = self.repo_target(&target_string)?;
    let prior_blob = git_may_fail(&self.vault_root, &args(&["rev-parse", &format!("HEAD:{repo_target}")]))
      .filter(|blob| !blob.is_empty());
    let operation = if prior_blob.is_some() {
      ProposalOperation::Edit
    } else {
      ProposalOperation::Create
    };
    let id = ProposalStore::new_id().map_err(|error| ProposalError::Store(error.to_string()))?;
    let worktree = self.worktrees_dir()?.join(&id);
    let branch = format!("proposals/{id}");
    if let Some(parent) = worktree.parent() {
      std::fs::create_dir_all(parent)?;
    }
    git(
      &self.vault_root,
      &[
        OsString::from("worktree"),
        OsString::from("add"),
        OsString::from("-b"),
        OsString::from(&branch),
        worktree.clone().into_os_string(),
        OsString::from(&base),
      ],
    )?;
    let prepared = Self::prepare_worktree(
      &worktree,
      &self.repo_prefix()?,
      &relative,
      request,
      &parsed,
      &id,
      identity,
    );
    if let Err(error) = prepared {
      self.cleanup(&id);
      return Err(error);
    }
    let new = NewProposal {
      agent_id: identity.id.clone(),
      agent_name: identity.name.clone(),
      operation,
      target_path: target_string,
      visibility,
      area,
      base_commit: base,
      prior_blob,
      idempotency_key: request.idempotency_key.clone(),
      session_label: request.session_label.clone(),
      task_label: request.task_label.clone(),
    };
    match store
      .insert(id.clone(), &new)
      .map_err(|error| ProposalError::Store(error.to_string()))?
    {
      InsertOutcome::Created(record) => Ok(record),
      InsertOutcome::Existing(existing) => {
        self.cleanup(&id);
        Ok(existing)
      }
    }
  }

  /// Approves a pending proposal (owner): re-checks the target
  /// blob against the base, cherry-picks the proposal commit onto
  /// the canonical branch under the agent identity, and cleans up. A moved
  /// canonical target conflicts and leaves everything untouched.
  ///
  /// # Errors
  ///
  /// Returns [`ProposalError::Conflict`] when the canonical target
  /// changed since submission, [`ProposalError::Locked`] when a
  /// merge is already running, and store/Git failures.
  pub fn approve(&self, id: &str) -> StdResult<ProposalRecord, ProposalError> {
    let store = self.store()?;
    let mut record = store
      .get(id)
      .map_err(|error| ProposalError::Store(error.to_string()))?
      .ok_or_else(|| ProposalError::NotFound(id.to_owned()))?;
    if record.status != ProposalStatus::Pending {
      return Err(ProposalError::InvalidState(format!(
        "proposal {id} is {}, not pending",
        record.status.label()
      )));
    }
    let _lock = MergeLock::acquire(self.lock_path()?)?;
    let repo_target = self.repo_target(&record.target_path)?;
    let current = git_may_fail(&self.vault_root, &args(&["rev-parse", &format!("HEAD:{repo_target}")]))
      .filter(|blob| !blob.is_empty());
    if current != record.prior_blob {
      return Err(ProposalError::Conflict(format!(
        "{} changed since the proposal was prepared; submit a fresh proposal",
        record.target_path
      )));
    }
    let branch = format!("proposals/{id}");
    let mut pick: Vec<OsString> = Vec::new();
    if git_may_fail(&self.vault_root, &args(&["config", "--get", "user.name"])).is_none_or(|name| name.is_empty()) {
      pick.push(OsString::from("-c"));
      pick.push(OsString::from(format!("user.name={}", configuration::APP_NAME)));
      pick.push(OsString::from("-c"));
      pick.push(OsString::from(format!(
        "user.email={}@localhost",
        configuration::APP_SLUG
      )));
    }
    pick.extend(args(&["cherry-pick", "--no-edit", &branch]));
    if let Err(error) = git(&self.vault_root, &pick) {
      let _ = git_may_fail(&self.vault_root, &args(&["cherry-pick", "--abort"]));
      return Err(ProposalError::Conflict(error.to_string()));
    }
    let landed = git(&self.vault_root, &args(&["rev-parse", "HEAD"]))?;
    self.cleanup(id);
    record.status = ProposalStatus::Approved;
    record.decided_at = Some(now_unix());
    record.decision_commit = Some(landed);
    store
      .update(&record)
      .map_err(|error| ProposalError::Store(error.to_string()))?;
    Ok(record)
  }

  /// Rejects a pending proposal (owner): deletes its branch and
  /// worktree and records the decision. The canonical vault is
  /// untouched.
  ///
  /// # Errors
  ///
  /// Returns failures from the store when the proposal is absent
  /// or no longer pending.
  pub fn reject(&self, id: &str) -> StdResult<ProposalRecord, ProposalError> {
    let store = self.store()?;
    let mut record = store
      .get(id)
      .map_err(|error| ProposalError::Store(error.to_string()))?
      .ok_or_else(|| ProposalError::NotFound(id.to_owned()))?;
    if record.status != ProposalStatus::Pending {
      return Err(ProposalError::InvalidState(format!(
        "proposal {id} is {}, not pending",
        record.status.label()
      )));
    }
    self.cleanup(id);
    record.status = ProposalStatus::Rejected;
    record.decided_at = Some(now_unix());
    store
      .update(&record)
      .map_err(|error| ProposalError::Store(error.to_string()))?;
    Ok(record)
  }

  /// Lists every recorded proposal, oldest first.
  ///
  /// # Errors
  ///
  /// Returns an error when the store cannot be read.
  pub fn list(&self) -> StdResult<Vec<ProposalRecord>, ProposalError> {
    self
      .store()?
      .list()
      .map_err(|error| ProposalError::Store(error.to_string()))
  }

  /// Finds one proposal by id.
  ///
  /// # Errors
  ///
  /// Returns an error when the store cannot be read.
  pub fn get(&self, id: &str) -> StdResult<Option<ProposalRecord>, ProposalError> {
    self
      .store()?
      .get(id)
      .map_err(|error| ProposalError::Store(error.to_string()))
  }

  /// Answers the unified diff that approval would land.
  ///
  /// # Errors
  ///
  /// Returns [`ProposalError::NotFound`] for unknown or decided
  /// proposals, and Git failures otherwise.
  pub fn diff(&self, id: &str) -> StdResult<String, ProposalError> {
    let record = self.get(id)?.ok_or_else(|| ProposalError::NotFound(id.to_owned()))?;
    if record.status != ProposalStatus::Pending {
      return Err(ProposalError::InvalidState(format!(
        "proposal {id} is {}, not pending",
        record.status.label()
      )));
    }
    let branch = format!("proposals/{id}");
    git(
      &self.vault_root,
      &args(&["diff", &format!("{}..{branch}", record.base_commit), "--"]),
    )
  }

  fn prepare_worktree(
    worktree: &Path,
    vault_prefix: &Path,
    relative: &Path,
    request: &SubmitProposal,
    parsed: &content::frontmatter::Entry,
    id: &str,
    identity: &AgentIdentity,
  ) -> StdResult<(), ProposalError> {
    let destination = worktree.join(vault_prefix).join(relative);
    if let Some(parent) = destination.parent() {
      std::fs::create_dir_all(parent)?;
    }
    std::fs::write(&destination, &request.content)?;
    let target_string = relative.to_string_lossy().into_owned();
    let repo_target = vault_prefix.join(relative).to_string_lossy().into_owned();
    let report = content::validate::validate(&worktree.join(vault_prefix))
      .map_err(|error| ProposalError::Store(format!("vault validation failed to run: {error}")))?;
    if !report.passed() {
      let mut messages: Vec<String> = report
        .violations
        .iter()
        .filter(|violation| {
          violation.contains(&target_string)
            || parsed
              .id
              .as_deref()
              .is_some_and(|entry_id| violation.contains(entry_id))
        })
        .cloned()
        .collect();
      if messages.is_empty() {
        messages = report.violations;
      }
      return Err(ProposalError::Validation(messages.join("; ")));
    }
    git(worktree, &args(&["add", "--", &repo_target]))?;
    let mut body = format!("Agent: {}\nProposal: {}", identity.name, id);
    if let Some(session) = &request.session_label {
      let _ = write!(body, "\nSession: {session}");
    }
    if let Some(task) = &request.task_label {
      let _ = write!(body, "\nTask: {task}");
    }
    let agent_name = format!("{}-agent", configuration::APP_SLUG);
    let email = format!("{agent_name}@{}.localhost", configuration::APP_SLUG);
    git(
      worktree,
      &[
        OsString::from("-c"),
        OsString::from(format!("user.name={agent_name}")),
        OsString::from("-c"),
        OsString::from(format!("user.email={email}")),
        OsString::from("commit"),
        OsString::from("--quiet"),
        OsString::from("-m"),
        OsString::from(format!("Propose {target_string}\n\n{body}")),
      ],
    )?;
    Ok(())
  }

  fn cleanup(&self, id: &str) {
    let worktree = self.worktrees_dir().map(|dir| dir.join(id));
    if let Ok(worktree) = worktree {
      let _ = git_may_fail(
        &self.vault_root,
        &args(&["worktree", "remove", "--force", &worktree.to_string_lossy()]),
      );
      let _ = std::fs::remove_dir_all(&worktree);
    }
    let _ = git_may_fail(&self.vault_root, &args(&["branch", "-D", &format!("proposals/{id}")]));
    let _ = git_may_fail(&self.vault_root, &args(&["worktree", "prune"]));
  }

  fn store(&self) -> StdResult<ProposalStore, ProposalError> {
    configuration::proposals_path(self.config.as_deref())
      .map(ProposalStore::at)
      .ok_or_else(|| ProposalError::Store("set APP_CONFIG or APP_CONFIG_HOME".to_owned()))
  }

  fn worktrees_dir(&self) -> StdResult<PathBuf, ProposalError> {
    let store_path = configuration::proposals_path(self.config.as_deref())
      .ok_or_else(|| ProposalError::Store("set APP_CONFIG or APP_CONFIG_HOME".to_owned()))?;
    Ok(store_path.parent().map_or_else(
      || PathBuf::from("proposal-worktrees"),
      |parent| parent.join("proposal-worktrees"),
    ))
  }

  fn lock_path(&self) -> StdResult<PathBuf, ProposalError> {
    Ok(self.worktrees_dir()?.join("..").join("proposal-merge.lock"))
  }
}

/// The lowercase spelling of a visibility band.
const fn visibility_word(visibility: Visibility) -> &'static str {
  match visibility {
    Visibility::Private => "private",
    Visibility::Internal => "internal",
    Visibility::Public => "public",
  }
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn targets_must_be_safe_vault_relative_entries() {
    let (visibility, area, relative) = safe_target("internal/memory/facts/x.md").expect("safe");
    assert_eq!(visibility, Visibility::Internal);
    assert_eq!(area, "memory");
    assert_eq!(relative, Path::new("internal/memory/facts/x.md"));
    for bad in [
      "../evil.md",
      "internal/memory/../../evil.md",
      "/abs/internal/memory/x.md",
      "internal/memory/x.txt",
      "internal/memory/x.md",
      "notes/memory/facts/x.md",
      "internal/notes/facts/x.md",
      "",
    ] {
      // one of these is valid by construction; assert the rest fail
      let result = safe_target(bad);
      if bad == "internal/memory/x.md" {
        assert!(result.is_ok(), "{bad}");
      } else {
        assert!(result.is_err(), "{bad} must be rejected, got {result:?}");
      }
    }
  }

  #[test]
  fn validation_display_carries_the_diagnostics() {
    let error = ProposalError::Validation("entry.md: id: must match pattern".to_owned());
    assert_eq!(
      error.to_string(),
      "proposal validation failed: entry.md: id: must match pattern"
    );
  }

  #[test]
  fn secret_shapes_are_detected_without_echoing() {
    assert!(contains_secret_shape("key AKIAIOSFODNN7EXAMPLE end"));
    assert!(contains_secret_shape("-----BEGIN PRIVATE KEY-----"));
    assert!(contains_secret_shape("token ghp_abcdef123456"));
    assert!(!contains_secret_shape(
      "a perfectly ordinary internal note about passwords in general"
    ));
  }

  fn entry(id: &str, title: &str, body: &str) -> String {
    format!(
      "---\nid: fact-{id}\ntype: fact\ntitle: {title}\ncreated: 2026-12-31\nmodified: 2026-12-31\nauthor: manual\nsource_tool: manual\nvisibility: internal\nlifecycle: active\ntags: []\n---\n\n{body}\n"
    )
  }

  fn run_git(dir: &Path, args: &[&str]) -> String {
    let output = Command::new("git")
      .arg("-C")
      .arg(dir)
      .args(args)
      .output()
      .expect("git runs");
    assert!(
      output.status.success(),
      "git {args:?} failed: {}",
      String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).trim().to_owned()
  }

  fn fixture(tag: &str) -> (PathBuf, ProposalService) {
    let base = std::env::temp_dir().join(format!("vault-proposals-svc-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let vault = base.join("vault");
    let config_dir = base.join("config");
    std::fs::create_dir_all(vault.join("internal/memory/facts")).expect("vault dirs");
    std::fs::create_dir_all(&config_dir).expect("config dir");
    let config = config_dir.join("config.toml");
    std::fs::write(&config, "default = 'test'\n").expect("config");
    run_git(&vault, &["init", "-q"]);
    run_git(&vault, &["config", "user.name", "Owner"]);
    run_git(&vault, &["config", "user.email", "owner@localhost"]);
    std::fs::write(
      vault.join("internal/memory/facts/existing.md"),
      entry("existing", "Existing", "V1 body"),
    )
    .expect("seed entry");
    run_git(&vault, &["add", "--", "."]);
    run_git(&vault, &["commit", "-q", "-m", "seed"]);
    (vault.clone(), ProposalService::new(vault, Some(config)))
  }

  fn identity() -> AgentIdentity {
    AgentIdentity {
      id: "agent-1".to_owned(),
      name: "researcher".to_owned(),
      mode: AgentMode::ProposeOnly,
      visibilities: vec![Visibility::Internal],
      areas: vec!["memory".to_owned()],
    }
  }

  fn submit(service: &ProposalService, content: String, target: &str) -> StdResult<ProposalRecord, ProposalError> {
    service.submit(
      &identity(),
      &SubmitProposal {
        content,
        target_path: target.to_owned(),
        idempotency_key: None,
        session_label: Some("s-1".to_owned()),
        task_label: None,
      },
    )
  }

  #[test]
  fn submit_then_approve_lands_one_agent_commit() {
    let (vault, service) = fixture("approve");
    let head_before = run_git(&vault, &["rev-parse", "HEAD"]);
    let content = entry("smoke-proposal", "Smoke Proposal", "PROPOSED body");
    let record = submit(&service, content.clone(), "internal/memory/facts/smoke-proposal.md").expect("submit");
    assert_eq!(record.status, ProposalStatus::Pending);
    assert_eq!(record.operation, ProposalOperation::Create);
    // Canonical checkout untouched: no file, same HEAD.
    assert!(!vault.join("internal/memory/facts/smoke-proposal.md").exists());
    assert_eq!(run_git(&vault, &["rev-parse", "HEAD"]), head_before);
    let branches = run_git(&vault, &["branch", "--list", &format!("proposals/{}", record.id)]);
    assert!(branches.contains(&record.id), "proposal branch exists: {branches}");

    let decided = service.approve(&record.id).expect("approve");
    assert_eq!(decided.status, ProposalStatus::Approved);
    let landed = vault.join("internal/memory/facts/smoke-proposal.md");
    assert_eq!(std::fs::read_to_string(&landed).expect("landed file"), content);
    assert_eq!(
      run_git(&vault, &["log", "-1", "--format=%an"]),
      format!("{}-agent", configuration::APP_SLUG)
    );
    let body = run_git(&vault, &["log", "-1", "--format=%b"]);
    assert!(body.contains(&format!("Proposal: {}", record.id)), "{body}");
    assert!(body.contains("Agent: researcher"), "{body}");
    assert!(body.contains("Session: s-1"), "{body}");
    assert_eq!(
      decided.decision_commit.as_deref(),
      Some(run_git(&vault, &["rev-parse", "HEAD"]).as_str())
    );
    assert_eq!(
      run_git(&vault, &["branch", "--list", &format!("proposals/{}", record.id)]),
      ""
    );
  }

  #[test]
  fn submit_then_approve_lands_in_a_vault_subdirectory() {
    // Deployed shape: the Git repository is the workspace root and
    // the vault lives in its `notes/` subdirectory. Preparation must
    // write and validate inside that subdirectory of the worktree,
    // not at the repository root.
    let base = std::env::temp_dir().join(format!("vault-proposals-subdir-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&base);
    let vault = base.join("notes");
    let config_dir = base.join("config");
    std::fs::create_dir_all(vault.join("internal/memory/facts")).expect("vault dirs");
    std::fs::create_dir_all(&config_dir).expect("config dir");
    let config = config_dir.join("config.toml");
    std::fs::write(&config, "default = 'test'\n").expect("config");
    run_git(&base, &["init", "-q"]);
    run_git(&base, &["config", "user.name", "Owner"]);
    run_git(&base, &["config", "user.email", "owner@localhost"]);
    std::fs::write(
      vault.join("internal/memory/facts/existing.md"),
      entry("existing", "Existing", "V1 body"),
    )
    .expect("seed entry");
    std::fs::write(base.join("README.md"), "# repo root\n").expect("repo readme");
    run_git(&base, &["add", "--", "."]);
    run_git(&base, &["commit", "-q", "-m", "seed"]);
    let service = ProposalService::new(vault.clone(), Some(config));

    let content = entry("subdir-smoke", "Subdir Smoke", "PROPOSED body");
    let record = submit(&service, content.clone(), "internal/memory/facts/subdir-smoke.md").expect("submit");
    assert_eq!(record.status, ProposalStatus::Pending);
    assert!(!vault.join("internal/memory/facts/subdir-smoke.md").exists());
    assert!(!base.join("internal/memory/facts/subdir-smoke.md").exists());
    let diff = service.diff(&record.id).expect("diff");
    assert!(diff.contains("PROPOSED body"), "diff shows proposal: {diff}");

    let decided = service.approve(&record.id).expect("approve");
    assert_eq!(decided.status, ProposalStatus::Approved);
    assert_eq!(
      std::fs::read_to_string(vault.join("internal/memory/facts/subdir-smoke.md")).expect("landed file"),
      content
    );
    assert!(!base.join("internal/memory/facts/subdir-smoke.md").exists());
  }

  #[test]
  fn reject_leaves_the_canonical_vault_untouched() {
    let (vault, service) = fixture("reject");
    let head_before = run_git(&vault, &["rev-parse", "HEAD"]);
    let record = submit(
      &service,
      entry("rejected-one", "Rejected", "nope"),
      "internal/memory/facts/rejected-one.md",
    )
    .expect("submit");
    let decided = service.reject(&record.id).expect("reject");
    assert_eq!(decided.status, ProposalStatus::Rejected);
    assert!(!vault.join("internal/memory/facts/rejected-one.md").exists());
    assert_eq!(run_git(&vault, &["rev-parse", "HEAD"]), head_before);
    assert_eq!(
      run_git(&vault, &["branch", "--list", &format!("proposals/{}", record.id)]),
      ""
    );
  }

  #[test]
  fn stale_edit_conflicts_instead_of_overwriting() {
    let (vault, service) = fixture("stale");
    let edited = entry("existing", "Existing", "V2 proposal body");
    let record = submit(&service, edited, "internal/memory/facts/existing.md").expect("submit");
    assert_eq!(record.operation, ProposalOperation::Edit);
    assert!(record.prior_blob.is_some());
    // The owner moves the canonical file forward underneath it.
    let owner_v3 = entry("existing", "Existing", "V3 canonical body");
    std::fs::write(vault.join("internal/memory/facts/existing.md"), &owner_v3).expect("write v3");
    run_git(&vault, &["add", "--", "."]);
    run_git(&vault, &["commit", "-q", "-m", "owner v3"]);

    let error = service.approve(&record.id).expect_err("approve must conflict");
    assert!(matches!(error, ProposalError::Conflict(_)), "{error:?}");
    assert_eq!(
      std::fs::read_to_string(vault.join("internal/memory/facts/existing.md")).expect("canonical"),
      owner_v3
    );
    assert_eq!(
      service.get(&record.id).expect("get").expect("present").status,
      ProposalStatus::Pending
    );
  }

  #[test]
  fn invalid_frontmatter_is_rejected_without_a_branch() {
    let (vault, service) = fixture("invalid");
    let broken = "---\nid: broken\ntitle: Nope\n---\n\nmissing contract fields\n";
    let error = submit(&service, broken.to_owned(), "internal/memory/facts/broken.md").expect_err("submit must fail");
    assert!(matches!(error, ProposalError::Validation(_)), "{error:?}");
    assert_eq!(run_git(&vault, &["branch", "--list", "proposals/*"]), "");
    assert!(!vault.join("internal/memory/facts/broken.md").exists());
  }

  #[test]
  fn out_of_scope_and_unsafe_targets_are_denied() {
    let (_vault, service) = fixture("scope");
    let content = entry("scoped", "Scoped", "body");
    let error = submit(&service, content.clone(), "private/memory/facts/scoped.md").expect_err("visibility scope");
    assert!(matches!(error, ProposalError::Validation(_)), "{error:?}");
    let error = submit(&service, content, "../escape.md").expect_err("traversal");
    assert!(matches!(error, ProposalError::InvalidTarget(_)), "{error:?}");
  }
}
