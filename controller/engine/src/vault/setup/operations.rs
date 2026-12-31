use {
  super::{
    git,
    model::{
      VaultAdoptionPreview,
      VaultSetupOutcome,
      VaultSetupRequest,
      VaultSetupSource,
      VaultSyncOutcome,
      VaultSyncPhase,
    },
    provider,
  },
  crate::__internal::prelude::*,
};

/// One-shot wizard prefill handed to the next `SetupService` by the CLI when
/// the app was launched from the website's create-vault deep link. The
/// installer path instead exports `VAULT_SETUP_*` variables, read as a
/// fallback when no deep link was offered in-process.
static SETUP_PREFILL: std::sync::OnceLock<WebVaultSetupPrefill> = std::sync::OnceLock::new();

/// Offers wizard prefill choices to the next local-app session in this process.
pub fn offer_setup_prefill(prefill: WebVaultSetupPrefill) {
  let _ = SETUP_PREFILL.set(prefill);
}

/// Returns the prefill offered for this process, if any.
pub fn offered_setup_prefill() -> Option<WebVaultSetupPrefill> {
  SETUP_PREFILL.get().cloned()
}

/// Previews adopting the existing Git repository at `path`, changing nothing.
///
/// # Errors
/// Returns an error if the folder is not an adoptable Git repository root, has staged changes,
/// or holds a file type adoption does not support.
pub fn preview_vault_adoption(root: &Path, path: &Path) -> Result<VaultAdoptionPreview> {
  Ok(preview_vault_adoption_with_snapshot(root, path)?.0)
}

/// Refuses adoption when an explicit or resolved config file is inside the repository.
///
/// # Errors
/// Returns an error when a config path resolves inside the repository or cannot be inspected.
pub fn validate_vault_config_outside(path: &Path, explicit_config: Option<&Path>) -> Result<()> {
  git::validate_config_outside(path, explicit_config)
}

/// Previews adoption and also returns a digest of the internal per-entry snapshot.
///
/// The digest covers metadata and content hashes for root files plus symlink targets. Directories
/// are moved intact as atomic top-level entries and their children are never traversed.
///
/// # Errors
/// Returns an error when the path is not adoptable, the selected vault override disagrees, or a
/// root file cannot be safely read for the confirmation digest.
pub fn preview_vault_adoption_with_snapshot(root: &Path, path: &Path) -> Result<(VaultAdoptionPreview, [u8; 32])> {
  let path = normalize_vault_setup_path(root, path)?;
  // Preview must resolve the selected vault exactly as confirmation will: a path that
  // Vault-root env overrides cannot be adopted, so it cannot be previewed for adoption either.
  let selected = configuration::env("VAULT_ROOT").ok();
  ensure_selected_path_matches(root, selected.as_deref(), &path)?;
  let inventory = git::adoption_inventory(&path)?;
  let digest = git::adoption_content_digest(&inventory.top_level, &path)?;
  Ok((
    VaultAdoptionPreview {
      path,
      backup_path: inventory.backup_path,
      top_level_entries: inventory
        .top_level
        .iter()
        .map(|entry| entry.file_name().to_string_lossy().into_owned())
        .collect(),
      files: inventory.files,
      directories: inventory.directories,
      symlinks: inventory.symlinks,
      bytes: inventory.bytes,
    },
    digest,
  ))
}

/// Creates a local repository, adopts an existing repository, clones an existing remote, or
/// creates a private hosted repository.
///
/// Hosted setup creates a baseline commit containing only generated visibility markers and makes
/// a best-effort first push; ongoing staging and pushing belong to `sync_vault`. Adoption instead copies existing files
/// into a backup folder using same-filesystem renames, preserving filesystem metadata; nothing
/// is committed, so callers can review the backup before recording it.
///
/// # Errors
/// Returns an error if the target, Git operation, provider request, or authentication fails.
pub async fn setup_vault(root: &Path, request: VaultSetupRequest) -> Result<VaultSetupOutcome> {
  let root = root.to_path_buf();
  spawn_blocking(move || setup_vault_blocking(&root, request))
    .await
    .map_err(|error| Error::TaskFailed {
      task: "vault setup",
      source: error,
    })?
}

/// Expands a setup path against the project root and resolves existing parent directories.
///
/// # Errors
/// Returns an error when the path cannot be expanded or its parent cannot be resolved.
pub fn normalize_vault_setup_path(root: &Path, path: &Path) -> Result<PathBuf> {
  let expanded = match path.to_str().and_then(|path| path.strip_prefix("~/")) {
    Some(relative) => home_dir().ok_or(Error::MissingHome)?.join(relative),
    None if path.is_absolute() => path.to_path_buf(),
    None => root.join(path),
  };
  git::absolute_target(&expanded)
}

fn setup_vault_blocking(root: &Path, request: VaultSetupRequest) -> Result<VaultSetupOutcome> {
  let selected = configuration::env("VAULT_ROOT").ok();
  setup_vault_blocking_with_override(root, request, selected.as_deref())
}

pub fn setup_vault_blocking_with_override(
  root: &Path,
  request: VaultSetupRequest,
  selected_override: Option<&str>,
) -> Result<VaultSetupOutcome> {
  validate_name(&request.name)?;
  let path = normalize_vault_setup_path(root, &request.path)?;
  ensure_selected_path_matches(root, selected_override, &path)?;
  ensure_adoption_confirmed(&request.source)?;
  match request.source {
    VaultSetupSource::Clone { url } => {
      validate_remote_url(&url)?;
      git::ensure_target_available(&path)?;
      git::prepare_parent(&path)?;
      let parent = path.parent().unwrap_or_else(|| Path::new("/"));
      let output = Command::new("git")
        .env("GIT_TERMINAL_PROMPT", "0")
        .args(["clone", "--"])
        .arg(&url)
        .arg(&path)
        .current_dir(parent)
        .output()
        .map_err(|error| Error::CommandSpawn {
          command: "git",
          path: path.clone(),
          source: error,
        })?;
      if !output.status.success() {
        return Err(Error::CommandFailed {
          command: "git",
          path: path.clone(),
          status: output.status,
          output: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        });
      }
      Ok(VaultSetupOutcome {
        path,
        remote_url: Some(url),
        backup_path: None,
      })
    }
    VaultSetupSource::ExistingRepository { expected_digest, .. } => {
      let backup_path = git::adopt_existing_repository(&path, expected_digest)?;
      Ok(VaultSetupOutcome {
        path,
        remote_url: None,
        backup_path,
      })
    }
    VaultSetupSource::Local => {
      git::initialize_local_repo(&path)?;
      Ok(VaultSetupOutcome {
        path,
        remote_url: None,
        backup_path: None,
      })
    }
    VaultSetupSource::GitHub { owner, repository } => {
      validate_provider_path(&owner, &repository)?;
      let token = configuration::external("GITHUB_TOKEN").map_err(|source| Error::VaultSetupMissingCredential {
        name: "GITHUB_TOKEN",
        source,
      })?;
      git::prepare_parent(&path)?;
      git::ensure_target_available(&path)?;
      let remote_url = provider::create_github_repository(&owner, &repository, &token)?;
      finish_hosted_setup(&path, remote_url, "GitHub")
    }
    VaultSetupSource::GitLab { namespace, repository } => {
      validate_provider_path(&namespace, &repository)?;
      let token = provider::gitlab_token()?;
      git::prepare_parent(&path)?;
      git::ensure_target_available(&path)?;
      let remote_url = provider::create_gitlab_repository(&namespace, &repository, &token)?;
      finish_hosted_setup(&path, remote_url, "GitLab")
    }
    VaultSetupSource::GoogleDrive => {
      validate_google_drive_folder(&path)?;
      git::prepare_parent(&path)?;
      git::ensure_target_available(&path)?;
      git::initialize_local_repo(&path)?;
      Ok(VaultSetupOutcome {
        path,
        remote_url: None,
        backup_path: None,
      })
    }
  }
}

/// Initializes the local repository for a newly created hosted remote,
/// attaches it as `origin`, and makes a best-effort first push (the sync
/// pass right after setup reports any failure).
fn finish_hosted_setup(path: &Path, remote_url: String, provider: &'static str) -> Result<VaultSetupOutcome> {
  git::initialize_local_repo(path).map_err(|error| Error::RemoteCreatedLocalSetupFailed {
    provider,
    remote_url: remote_url.clone(),
    source: Box::new(error),
  })?;
  git::add_origin(path, &remote_url).map_err(|error| Error::RemoteCreatedLocalSetupFailed {
    provider,
    remote_url: remote_url.clone(),
    source: Box::new(error),
  })?;
  let _ = git::push_current_branch(path);
  Ok(VaultSetupOutcome {
    path: path.to_path_buf(),
    remote_url: Some(remote_url),
    backup_path: None,
  })
}

/// Commits pending changes in the vault's visibility trees and pushes them
/// to `origin` when the repository has one.
///
/// The vault itself never leaves the machine: Git sync carries commits to
/// the owner's own GitHub/GitLab remote, and a vault placed in a Google
/// Drive synced folder is carried by Drive. Passes are scoped to the
/// `public`/`internal`/`private` trees, skip files touched in the last
/// couple of seconds, and stop rather than merge when the remote moved or
/// the worktree is conflicted.
///
/// # Errors
/// Returns an error when the path is not a Git work tree or Git cannot run.
/// Push and commit conflicts are reported as `Conflict`/`Failed` outcomes.
pub async fn sync_vault(path: &Path) -> Result<VaultSyncOutcome> {
  let path = path.to_path_buf();
  spawn_blocking(move || sync_vault_blocking(&path))
    .await
    .map_err(|error| Error::TaskFailed {
      task: "vault sync",
      source: error,
    })?
}

pub fn sync_vault_blocking(path: &Path) -> Result<VaultSyncOutcome> {
  if !path.is_dir() {
    return Err(Error::InvalidVaultSetup(format!(
      "vault folder does not exist: {}",
      path.display()
    )));
  }
  if !git::is_git_work_tree(path)? {
    return Err(Error::InvalidVaultSetup(format!(
      "vault folder is not inside a Git repository: {}",
      path.display()
    )));
  }
  let destination =
    git::origin_url(path).or_else(|| is_google_drive_folder(path, None).then(|| path.display().to_string()));
  let outcome = |phase, committed, pushed, detail: String| VaultSyncOutcome {
    phase,
    committed,
    pushed,
    destination: destination.clone(),
    detail,
  };
  let paths = git::vault_visibility_paths(path);
  if git::has_unmerged_changes(path, &paths)? {
    return Ok(outcome(
      VaultSyncPhase::Conflict,
      false,
      false,
      "Unresolved merge conflicts in the vault; resolve them with Git, then sync again.".into(),
    ));
  }
  if !git::vault_changes_have_settled(path, &paths)? {
    return Ok(outcome(
      VaultSyncPhase::Pending,
      false,
      false,
      "Waiting for the latest edits to settle before committing.".into(),
    ));
  }
  let committed = git::commit_vault_changes(path, &paths)?;
  match git::push_current_branch(path)? {
    git::VaultPushOutcome::Pushed => Ok(outcome(
      VaultSyncPhase::Synced,
      committed,
      true,
      if committed {
        "Committed vault changes and pushed them to your remote.".into()
      } else {
        "Vault is in sync with your remote.".into()
      },
    )),
    git::VaultPushOutcome::NoOrigin => Ok(outcome(
      VaultSyncPhase::LocalOnly,
      committed,
      false,
      if destination.is_some() {
        "Committed locally; Drive keeps this folder synced.".into()
      } else if committed {
        "Committed locally. No Git remote is configured, so nothing was pushed.".into()
      } else {
        "No uncommitted vault changes and no Git remote is configured.".into()
      },
    )),
    git::VaultPushOutcome::Conflict(detail) => Ok(outcome(
      VaultSyncPhase::Conflict,
      committed,
      false,
      format!("Your remote has newer commits; pull and reconcile with Git before syncing again. {detail}"),
    )),
    git::VaultPushOutcome::Failed(detail) => Ok(outcome(
      VaultSyncPhase::Failed,
      committed,
      false,
      if detail.is_empty() {
        "Pushing to your remote failed; sync will retry.".into()
      } else {
        format!("Pushing to your remote failed; sync will retry. {detail}")
      },
    )),
  }
}

/// Whether `path` looks like it lives inside a Google Drive synced folder:
/// a known folder name on the way down, or anywhere under the folder named
/// by `GOOGLE_DRIVE_SYNC_ROOT`.
fn is_google_drive_folder(path: &Path, sync_root: Option<&Path>) -> bool {
  if sync_root.is_some_and(|root| path.starts_with(root)) {
    return true;
  }
  path.components().any(|component| {
    let name = component.as_os_str().to_string_lossy().to_lowercase();
    name == "google drive" || name == "my drive" || name == "google-drive" || name.starts_with("googledrive")
  })
}

fn validate_google_drive_folder(path: &Path) -> Result<()> {
  let sync_root = configuration::env("GOOGLE_DRIVE_SYNC_ROOT")
    .ok()
    .filter(|value| !value.trim().is_empty())
    .map(PathBuf::from);
  if is_google_drive_folder(path, sync_root.as_deref()) {
    return Ok(());
  }
  Err(Error::InvalidVaultSetup(
    "choose a folder inside your Google Drive synced folder (for example ~/Google Drive/My Drive/notes), \
     or set GOOGLE_DRIVE_SYNC_ROOT to the synced root first"
      .into(),
  ))
}

fn ensure_selected_path_matches(root: &Path, selected_override: Option<&str>, path: &Path) -> Result<()> {
  let Some(selected) = selected_override else {
    return Ok(());
  };
  let selected = selected.trim();
  if !selected.is_empty() && normalize_vault_setup_path(root, Path::new(selected))? != path {
    return Err(Error::InvalidVaultSetup(format!(
      "the {} environment variable selects a different vault path",
      configuration::env_key("VAULT_ROOT")
    )));
  }
  Ok(())
}

fn ensure_adoption_confirmed(source: &VaultSetupSource) -> Result<()> {
  if matches!(source, VaultSetupSource::ExistingRepository { confirmed: false, .. }) {
    return Err(Error::InvalidVaultSetup(
      "adopting an existing repository requires confirmation that existing files will move into a backup folder".into(),
    ));
  }
  if matches!(
    source,
    VaultSetupSource::ExistingRepository {
      expected_digest: None,
      ..
    }
  ) {
    return Err(Error::InvalidVaultSetup(
      "adopting an existing repository requires a matching preview confirmation".into(),
    ));
  }
  Ok(())
}

pub fn validate_name(name: &str) -> Result<()> {
  if name.is_empty()
    || !name
      .bytes()
      .all(|byte| byte.is_ascii_alphanumeric() || b"-_".contains(&byte))
  {
    return Err(Error::InvalidVaultSetup(
      "vault name must contain only letters, numbers, hyphens, and underscores".into(),
    ));
  }
  Ok(())
}

fn validate_provider_path(namespace: &str, repository: &str) -> Result<()> {
  let valid = |value: &str| {
    !value.is_empty()
      && value
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
  };
  if !namespace.split('/').all(valid) || !valid(repository) {
    return Err(Error::InvalidVaultSetup(
      "invalid provider namespace or repository name".into(),
    ));
  }
  Ok(())
}

pub fn validate_remote_url(url: &str) -> Result<()> {
  let invalid = || {
    Error::InvalidVaultSetup(
      "clone source must be an absolute local path or an HTTPS, SSH, Git, or SCP-style repository URL".into(),
    )
  };
  let valid_user = |value: &str| {
    !value.is_empty()
      && value
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b"-_.".contains(&byte))
  };
  let valid_host = |value: &str| {
    !value.is_empty()
      && !value.starts_with('-')
      && !value.starts_with('.')
      && value
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b"-.[]:".contains(&byte))
  };
  let valid_repository_path = |value: &str| {
    !value.is_empty()
      && !value.starts_with('-')
      && value
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b"-_.~/+%".contains(&byte))
  };
  if url.is_empty()
    || url.trim() != url
    || url.chars().any(char::is_control)
    || url.contains('?')
    || url.contains('#')
    || url.starts_with('-')
  {
    return Err(invalid());
  }
  if Path::new(url).is_absolute() {
    return Ok(());
  }
  if let Some((scheme, rest)) = url.split_once("://") {
    if !matches!(scheme, "https" | "ssh" | "git") {
      return Err(invalid());
    }
    let (authority, repository_path) = rest.split_once('/').ok_or_else(invalid)?;
    let host = match authority.split_once('@') {
      Some((user, host)) if scheme == "ssh" && valid_user(user) && !host.contains('@') => host,
      Some(_) => return Err(invalid()),
      None => authority,
    };
    if !valid_host(host) || !valid_repository_path(repository_path) {
      return Err(invalid());
    }
    return Ok(());
  }
  let Some((authority, repository_path)) = url.split_once(':') else {
    return Err(invalid());
  };
  let host = match authority.split_once('@') {
    Some((user, host)) if valid_user(user) && !host.contains('@') => host,
    Some(_) => return Err(invalid()),
    None => authority,
  };
  if !valid_host(host) || !valid_repository_path(repository_path) {
    return Err(invalid());
  }
  Ok(())
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn rejects_remote_urls_with_embedded_credentials() {
    assert!(validate_remote_url("https://token@example.com/repo.git").is_err());
    assert!(validate_remote_url("git@example.com:owner/repo.git").is_ok());
  }

  #[test]
  fn accepts_only_supported_clone_transports() {
    for source in [
      "https://example.com/owner/repo.git",
      "ssh://git@example.com/owner/repo.git",
      "git://example.com/owner/repo.git",
      "git@example.com:owner/repo.git",
      "/tmp/repositories/repo.git",
    ] {
      assert!(validate_remote_url(source).is_ok(), "{source}");
    }
    for source in [
      "ext::sh -c evil",
      "custom::helper",
      "http://example.com/owner/repo.git",
      "file:///tmp/repo.git",
      "../repo.git",
      "--upload-pack=sh",
      "example.com:repo;touch /tmp/pwned",
      "ssh://example.com/repo.git;touch",
      "ssh://git:secret@example.com/repo.git",
    ] {
      assert!(validate_remote_url(source).is_err(), "{source}");
    }
  }

  #[test]
  fn encodes_nested_gitlab_namespace() {
    assert!(validate_provider_path("group/subgroup", "notes").is_ok());
  }

  #[test]
  fn selected_path_override_must_match_preview_and_setup_path() {
    let root = std::env::temp_dir();
    let selected_path = root.join("selected-vault");
    assert!(ensure_selected_path_matches(&root, Some("selected-vault"), &selected_path).is_ok());
    assert!(ensure_selected_path_matches(&root, Some(""), &selected_path).is_ok());
    assert!(ensure_selected_path_matches(&root, None, &selected_path).is_ok());
    let error = ensure_selected_path_matches(&root, Some("other-vault"), &selected_path)
      .expect_err("a conflicting override should be refused");
    assert!(
      error.to_string().contains(&configuration::env_key("VAULT_ROOT")),
      "{error}"
    );
  }

  #[test]
  fn recognizes_google_drive_synced_folders() {
    assert!(is_google_drive_folder(Path::new("/home/you/Google Drive/notes"), None));
    assert!(is_google_drive_folder(
      Path::new("/home/you/Library/CloudStorage/GoogleDrive-you@example.com/My Drive/notes"),
      None
    ));
    assert!(is_google_drive_folder(
      Path::new("/home/you/drive/notes"),
      Some(Path::new("/home/you/drive"))
    ));
    assert!(!is_google_drive_folder(Path::new("/home/you/notes"), None));
    assert!(validate_google_drive_folder(Path::new("/home/you/Google Drive/My Drive/notes")).is_ok());
    assert!(validate_google_drive_folder(Path::new("/home/you/plain-notes")).is_err());
  }

  #[test]
  fn validates_config_names() {
    assert!(validate_name("private-notes_1").is_ok());
    assert!(validate_name("../other").is_err());
  }
}
