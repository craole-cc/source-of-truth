//! Creates or clones a vault repository and persists its selected location.

use crate::__internal::prelude::*;

/// Where a vault repository should come from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VaultSetupSource {
  /// Create a local Git repository without publishing any existing files.
  Local,
  /// Clone an existing Git repository.
  Clone { url: String },
  /// Create a private GitHub repository and attach it as `origin`.
  GitHub { owner: String, repository: String },
  /// Create a private GitLab project and attach it as `origin`.
  GitLab { namespace: String, repository: String },
}

/// Values supplied by a caller when setting up a vault.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VaultSetupRequest {
  /// The name used for the vault's configuration entry.
  pub name: String,
  /// The local checkout directory.
  pub path: PathBuf,
  /// The local or remote setup operation.
  pub source: VaultSetupSource,
}

/// The result of creating or cloning a vault repository.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct VaultSetupOutcome {
  /// The absolute local vault path.
  pub path: PathBuf,
  /// The configured remote URL, when the repository has one.
  pub remote_url: Option<String>,
}

/// Whether the configured vault path is absent or already usable.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum VaultSetupState {
  /// The selected path is missing and can be used by setup.
  Missing { path: PathBuf },
  /// The selected path exists inside a Git repository.
  Ready { path: PathBuf },
}

mod config;
mod git;
mod provider;

pub use config::{
  probe_vault_setup,
  save_vault_config,
  selected_vault_path,
  validate_vault_config_name,
};

/// Creates a local repository, clones an existing remote, or creates a private hosted repository.
///
/// This operation never stages or pushes existing vault files. Hosted setup creates a baseline
/// commit containing only generated visibility markers; callers can review content before pushing.
///
/// # Errors
/// Returns an error if the target, Git operation, provider request, or authentication fails.
pub async fn setup_vault(root: &Path, request: VaultSetupRequest) -> Result<VaultSetupOutcome> {
  let root = root.to_path_buf();
  spawn_blocking(move || setup_vault_blocking(&root, request))
    .await
    .map_err(|error| Error::VaultSetupOperation {
      operation: "run vault setup",
      detail: error.to_string(),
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
  let selected = var("SOT_VAULT_ROOT").ok();
  setup_vault_blocking_with_override(root, request, selected.as_deref())
}

fn setup_vault_blocking_with_override(
  root: &Path,
  request: VaultSetupRequest,
  selected_override: Option<&str>,
) -> Result<VaultSetupOutcome> {
  validate_name(&request.name)?;
  let path = normalize_vault_setup_path(root, &request.path)?;
  if let Some(selected) = selected_override {
    let selected = selected.trim();
    if !selected.is_empty() && normalize_vault_setup_path(root, Path::new(selected))? != path {
      return Err(Error::InvalidVaultSetup(
        "the SOT_VAULT_ROOT environment variable selects a different vault path".into(),
      ));
    }
  }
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
        .map_err(|error| Error::VaultSetupCommand {
          command: "git",
          path: path.clone(),
          detail: error.to_string(),
        })?;
      if !output.status.success() {
        return Err(Error::VaultSetupCommand {
          command: "git",
          path: path.clone(),
          detail: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
        });
      }
      Ok(VaultSetupOutcome {
        path,
        remote_url: Some(url),
      })
    }
    VaultSetupSource::Local => {
      git::initialize_local_repo(&path)?;
      Ok(VaultSetupOutcome { path, remote_url: None })
    }
    VaultSetupSource::GitHub { owner, repository } => {
      validate_provider_path(&owner, &repository)?;
      let token = var("GITHUB_TOKEN").map_err(|_| Error::VaultSetupMissingCredential("GITHUB_TOKEN"))?;
      git::prepare_parent(&path)?;
      git::ensure_target_available(&path)?;
      let remote_url = provider::create_github_repository(&owner, &repository, &token)?;
      git::initialize_local_repo(&path).map_err(|error| Error::VaultSetupRemoteCreated {
        provider: "GitHub",
        remote_url: remote_url.clone(),
        detail: format!("local vault {} could not be initialized: {error}", path.display()),
      })?;
      git::add_origin(&path, &remote_url).map_err(|error| Error::VaultSetupRemoteCreated {
        provider: "GitHub",
        remote_url: remote_url.clone(),
        detail: error.to_string(),
      })?;
      Ok(VaultSetupOutcome {
        path,
        remote_url: Some(remote_url),
      })
    }
    VaultSetupSource::GitLab { namespace, repository } => {
      validate_provider_path(&namespace, &repository)?;
      let token = provider::gitlab_token()?;
      git::prepare_parent(&path)?;
      git::ensure_target_available(&path)?;
      let remote_url = provider::create_gitlab_repository(&namespace, &repository, &token)?;
      git::initialize_local_repo(&path).map_err(|error| Error::VaultSetupRemoteCreated {
        provider: "GitLab",
        remote_url: remote_url.clone(),
        detail: format!("local vault {} could not be initialized: {error}", path.display()),
      })?;
      git::add_origin(&path, &remote_url).map_err(|error| Error::VaultSetupRemoteCreated {
        provider: "GitLab",
        remote_url: remote_url.clone(),
        detail: error.to_string(),
      })?;
      Ok(VaultSetupOutcome {
        path,
        remote_url: Some(remote_url),
      })
    }
  }
}

fn validate_name(name: &str) -> Result<()> {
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

fn validate_remote_url(url: &str) -> Result<()> {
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
  fn validates_config_names() {
    assert!(validate_name("private-notes_1").is_ok());
    assert!(validate_name("../other").is_err());
  }
}
