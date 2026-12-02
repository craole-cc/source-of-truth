use crate::__internal::prelude::*;

pub(in crate::vault::setup) fn absolute_target(path: &Path) -> Result<PathBuf> {
  if !path.is_absolute() {
    return Err(Error::InvalidVaultSetup("vault path must be absolute".into()));
  }
  let mut normalized = PathBuf::new();
  for component in path.components() {
    match component {
      Component::RootDir | Component::Prefix(_) => normalized.push(component.as_os_str()),
      Component::CurDir => {}
      Component::ParentDir => {
        normalized.pop();
      }
      Component::Normal(part) => normalized.push(part),
    }
  }
  let mut ancestor = normalized.clone();
  let mut suffix = Vec::new();
  loop {
    match symlink_metadata(&ancestor) {
      Ok(metadata) => {
        if suffix.is_empty() && metadata.file_type().is_symlink() {
          return Err(Error::InvalidVaultSetup("vault target must not be a symlink".into()));
        }
        let mut result = ancestor
          .canonicalize()
          .map_err(|error| Error::file("could not resolve vault path", &ancestor, error))?;
        for part in suffix.iter().rev() {
          result.push(part);
        }
        return Ok(result);
      }
      Err(error) if error.kind() == ErrorKind::NotFound => {
        let part = ancestor
          .file_name()
          .ok_or_else(|| Error::InvalidVaultSetup("vault path needs a final directory name".into()))?;
        suffix.push(part.to_os_string());
        ancestor.pop();
      }
      Err(error) => return Err(Error::file("could not inspect vault path", &ancestor, error)),
    }
  }
}

pub(super) fn ensure_target_available(path: &Path) -> Result<()> {
  match symlink_metadata(path) {
    Ok(metadata) => {
      if metadata.file_type().is_symlink() || !metadata.is_dir() || read_dir(path)?.next().is_some() {
        return Err(Error::VaultSetupTargetExists(path.to_path_buf()));
      }
    }
    Err(error) if error.kind() == ErrorKind::NotFound => {}
    Err(error) => return Err(Error::file("could not inspect vault target", path, error)),
  }
  Ok(())
}

pub(super) fn prepare_parent(path: &Path) -> Result<()> {
  let parent = path
    .parent()
    .ok_or_else(|| Error::InvalidVaultSetup("vault path needs a parent directory".into()))?;
  create_dir_all(parent).map_err(|error| Error::file("could not create vault parent directory", parent, error))
}

pub(super) fn initialize_local_repo(path: &Path) -> Result<()> {
  prepare_parent(path)?;
  let mut is_repo = false;
  match symlink_metadata(path) {
    Ok(metadata) => {
      if metadata.file_type().is_symlink() || !metadata.is_dir() {
        return Err(Error::VaultSetupTargetExists(path.to_path_buf()));
      }
      let top = Command::new("git")
        .args(["rev-parse", "--show-toplevel"])
        .current_dir(path)
        .output()
        .map_err(|error| Error::VaultSetupCommand {
          command: "git",
          path: path.to_path_buf(),
          detail: error.to_string(),
        })?;
      if top.status.success() {
        let root = String::from_utf8_lossy(&top.stdout).trim().to_owned();
        let root = PathBuf::from(root)
          .canonicalize()
          .map_err(|error| Error::file("could not resolve Git root", path, error))?;
        if root != path {
          return Err(Error::InvalidVaultSetup(
            "local vault path must be the Git repository root".into(),
          ));
        }
        is_repo = true;
      } else if read_dir(path)?.next().is_some() {
        return Err(Error::VaultSetupTargetExists(path.to_path_buf()));
      }
    }
    Err(error) if error.kind() == ErrorKind::NotFound => {}
    Err(error) => return Err(Error::file("could not inspect vault target", path, error)),
  }
  create_dir_all(path).map_err(|error| Error::file("could not create vault directory", path, error))?;
  if !is_repo {
    run_git(path, &["init", "--quiet"])?;
  }
  ensure_initial_commit(path)
}

fn ensure_initial_commit(path: &Path) -> Result<()> {
  let staged = Command::new("git")
    .args(["diff", "--cached", "--quiet"])
    .current_dir(path)
    .status()
    .map_err(|error| Error::VaultSetupCommand {
      command: "git",
      path: path.to_path_buf(),
      detail: error.to_string(),
    })?;
  if !staged.success() {
    return Err(Error::InvalidVaultSetup(
      "refusing to create an initial commit while staged content is present".into(),
    ));
  }
  let markers = scaffold_vault(path)?;
  let has_commit = Command::new("git")
    .args(["rev-parse", "--verify", "HEAD"])
    .current_dir(path)
    .output()
    .is_ok_and(|output| output.status.success());
  if has_commit && markers.is_empty() {
    return Ok(());
  }
  let marker_paths = markers.iter().map(PathBuf::as_path).collect::<Vec<_>>();
  if !marker_paths.is_empty() {
    let output = Command::new("git")
      .arg("add")
      .arg("--")
      .args(&marker_paths)
      .current_dir(path)
      .output()
      .map_err(|error| Error::VaultSetupCommand {
        command: "git",
        path: path.to_path_buf(),
        detail: error.to_string(),
      })?;
    if !output.status.success() {
      return Err(Error::VaultSetupCommand {
        command: "git",
        path: path.to_path_buf(),
        detail: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
      });
    }
  }
  let mut commit = Command::new("git");
  commit
    .args([
      "-c",
      "user.name=Source of Truth",
      "-c",
      "user.email=source-of-truth@localhost",
      "commit",
      "--quiet",
      "-m",
    ])
    .arg(if has_commit {
      "Add vault visibility directories"
    } else {
      "Initialize vault"
    });
  if !has_commit && marker_paths.is_empty() {
    commit.arg("--allow-empty");
  } else {
    commit.arg("--only").arg("--").args(&marker_paths);
  }
  let output = commit
    .current_dir(path)
    .output()
    .map_err(|error| Error::VaultSetupCommand {
      command: "git",
      path: path.to_path_buf(),
      detail: error.to_string(),
    })?;
  if !output.status.success() {
    return Err(Error::VaultSetupCommand {
      command: "git",
      path: path.to_path_buf(),
      detail: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
    });
  }
  Ok(())
}

fn scaffold_vault(path: &Path) -> Result<Vec<PathBuf>> {
  let mut markers = Vec::new();
  for directory in [
    "public",
    "internal",
    "private",
    "public/memory",
    "public/rules",
    "public/skills",
    "internal/memory",
    "internal/rules",
    "internal/skills",
    "private/memory",
    "private/rules",
    "private/skills",
  ] {
    let folder = path.join(directory);
    create_dir_all(&folder)
      .map_err(|error| Error::file("could not create vault visibility directory", &folder, error))?;
    let marker = PathBuf::from(directory).join(".gitkeep");
    let marker_path = path.join(&marker);
    match OpenOptions::new().write(true).create_new(true).open(&marker_path) {
      Ok(mut file) => {
        file
          .write_all(b"Vault visibility directory.\n")
          .map_err(|error| Error::file("could not write vault directory marker", &marker_path, error))?;
        markers.push(marker);
      }
      Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
      Err(error) => {
        return Err(Error::file(
          "could not create vault directory marker",
          &marker_path,
          error,
        ));
      }
    }
  }
  Ok(markers)
}

pub(super) fn add_origin(path: &Path, url: &str) -> Result<()> {
  run_git(path, &["remote", "add", "origin", url])
}

pub(super) fn run_git(path: &Path, arguments: &[&str]) -> Result<()> {
  let output = Command::new("git")
    .env("GIT_TERMINAL_PROMPT", "0")
    .args(arguments)
    .current_dir(path)
    .output()
    .map_err(|error| Error::VaultSetupCommand {
      command: "git",
      path: path.to_path_buf(),
      detail: error.to_string(),
    })?;
  if output.status.success() {
    return Ok(());
  }
  Err(Error::VaultSetupCommand {
    command: "git",
    path: path.to_path_buf(),
    detail: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
  })
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn creates_scaffold_commit_without_staging_user_files() {
    let directory = TestDirectory::new();
    let vault = directory.0.join("nested/vault");

    initialize_local_repo(&vault).expect("local vault should be initialized");

    let paths = git_output(&vault, &["show", "--format=", "--name-only", "HEAD"]);
    let committed = String::from_utf8_lossy(&paths.stdout);
    assert!(committed.contains("public/.gitkeep"));
    assert!(committed.contains("internal/.gitkeep"));
    assert!(committed.contains("private/.gitkeep"));
    for visibility in ["public", "internal", "private"] {
      for area in ["memory", "rules", "skills"] {
        assert!(committed.contains(&format!("{visibility}/{area}/.gitkeep")));
      }
    }
    assert_eq!(
      String::from_utf8_lossy(&git_output(&vault, &["status", "--porcelain"]).stdout),
      ""
    );
  }

  #[test]
  fn commits_only_generated_markers_in_existing_repository() {
    let directory = TestDirectory::new();
    let vault = directory.0.join("existing-repository");
    create_dir_all(&vault).expect("repository directory should be created");
    git_output(&vault, &["init", "--quiet"]);
    write(vault.join("private-note.md"), "untracked\n").expect("private note should be written");

    initialize_local_repo(&vault).expect("existing repository should be prepared");

    let output = git_output(&vault, &["show", "--format=", "--name-only", "HEAD"]);
    let committed = String::from_utf8_lossy(&output.stdout);
    assert!(committed.contains("public/.gitkeep"));
    assert!(!committed.contains("private-note.md"));
    assert!(
      String::from_utf8_lossy(&git_output(&vault, &["status", "--porcelain"]).stdout).contains("?? private-note.md")
    );
    assert_eq!(read_to_string(vault.join("private-note.md")).unwrap(), "untracked\n");
  }

  #[test]
  fn refuses_nonempty_non_repository_target() {
    let directory = TestDirectory::new();
    let vault = directory.0.join("existing");
    create_dir_all(&vault).expect("target should be created");
    write(vault.join("keep.txt"), "keep\n").expect("existing file should be written");

    assert!(initialize_local_repo(&vault).is_err());

    assert_eq!(read_to_string(vault.join("keep.txt")).unwrap(), "keep\n");
    assert!(!vault.join(".git").exists());
  }

  #[test]
  fn refuses_to_commit_existing_staged_content() {
    let directory = TestDirectory::new();
    let vault = directory.0.join("existing-repository");
    create_dir_all(&vault).expect("repository directory should be created");
    git_output(&vault, &["init", "--quiet"]);
    write(vault.join("private-note.md"), "staged\n").expect("private note should be written");
    git_output(&vault, &["add", "--", "private-note.md"]);

    assert!(initialize_local_repo(&vault).is_err());

    let staged = git_output(&vault, &["diff", "--cached", "--name-only"]);
    assert_eq!(String::from_utf8_lossy(&staged.stdout).trim(), "private-note.md");
    assert!(!vault.join("public/.gitkeep").exists());
  }

  #[test]
  fn clones_a_local_repository_and_keeps_origin() {
    let directory = TestDirectory::new();
    let source = directory.0.join("source");
    initialize_local_repo(&source).expect("source repository should be initialized");
    let clone = directory.0.join("clone");
    let outcome = super::super::setup_vault_blocking_with_override(
      &directory.0,
      VaultSetupRequest {
        name: "clone".into(),
        path: clone.clone(),
        source: VaultSetupSource::Clone {
          url: source.to_string_lossy().into_owned(),
        },
      },
      None,
    )
    .expect("existing local repository should be cloned");

    assert_eq!(outcome.path, clone);
    assert!(clone.join("public/.gitkeep").exists());
    assert_eq!(
      String::from_utf8_lossy(&git_output(&clone, &["remote", "get-url", "origin"]).stdout).trim(),
      source.to_string_lossy()
    );
  }

  fn git_output(path: &Path, arguments: &[&str]) -> std::process::Output {
    Command::new("git")
      .args(arguments)
      .current_dir(path)
      .output()
      .expect("git should run")
  }

  struct TestDirectory(PathBuf);

  impl TestDirectory {
    fn new() -> Self {
      let nonce = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("clock should be after epoch")
        .as_nanos();
      let path = temp_dir().join(format!("sot-vault-setup-{}-{nonce}", id()));
      create_dir_all(&path).expect("test directory should be created");
      Self(path)
    }
  }

  impl Drop for TestDirectory {
    fn drop(&mut self) {
      let _ = remove_dir_all(&self.0);
    }
  }
}
