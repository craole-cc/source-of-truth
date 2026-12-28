use {
  super::MAX_PATH_BYTES,
  crate::__internal::prelude::*,
};

pub(super) fn configured_state_dir(root: &Path) -> Result<PathBuf> {
  select_state_dir(
    root,
    configuration::env_os("VAULT_STATE_DIR"),
    configuration::external_os("XDG_STATE_HOME"),
    configuration::external_os("HOME"),
  )
}

fn select_state_dir(
  root: &Path,
  explicit: Option<OsString>,
  xdg: Option<OsString>,
  home: Option<OsString>,
) -> Result<PathBuf> {
  if let Some(path) = explicit {
    return Ok(PathBuf::from(path));
  }
  let mut hasher = DefaultHasher::new();
  root.hash(&mut hasher);
  let identity = format!("{:016x}", hasher.finish());
  if let Some(path) = xdg.map(PathBuf::from)
    && path.is_absolute()
  {
    return Ok(path.join("sot/vault").join(identity));
  }
  if let Some(home) = home {
    let legacy = PathBuf::from(home).join(".local/state/sot/vault").join(&identity);
    match fs::symlink_metadata(&legacy) {
      Ok(_) => return Ok(legacy),
      Err(error) if error.kind() == ErrorKind::NotFound => (),
      Err(source) => {
        return Err(Error::VaultStateIo {
          operation: "could not inspect the existing vault state",
          path: legacy,
          source,
        });
      }
    }
  }
  Ok(root.join(".local/state/sot/vault"))
}

pub(super) fn canonicalize_candidate(path: &Path) -> Result<PathBuf> {
  let mut normalized = PathBuf::new();
  for component in path.components() {
    match component {
      Component::CurDir => (),
      Component::ParentDir => {
        normalized.pop();
      }
      other => normalized.push(other.as_os_str()),
    }
  }
  let mut ancestor = normalized;
  let mut suffix = Vec::new();
  while !ancestor.exists() {
    let name = ancestor
      .file_name()
      .ok_or(Error::VaultStateInvalid {
        reason: "vault state directory has no existing ancestor",
      })?
      .to_os_string();
    suffix.push(name);
    if !ancestor.pop() {
      return Err(Error::VaultStateInvalid {
        reason: "vault state directory has no existing ancestor",
      });
    }
  }
  let mut canonical = ancestor.canonicalize().map_err(|source| Error::VaultStateIo {
    operation: "could not resolve the vault state parent",
    path: ancestor.clone(),
    source,
  })?;
  for component in suffix.into_iter().rev() {
    canonical.push(component);
  }
  Ok(canonical)
}

pub(super) fn check_state_owner(state_dir: &Path, root: &Path) -> Result<()> {
  let marker = state_dir.join("repository.root");
  if marker.exists() {
    if fs::symlink_metadata(&marker)
      .map_err(|source| Error::VaultStateIo {
        operation: "could not inspect the vault state ownership marker",
        path: marker.clone(),
        source,
      })?
      .file_type()
      .is_symlink()
    {
      return Err(Error::VaultStateInvalid {
        reason: "vault state ownership marker must not be a symlink",
      });
    }
    let owner = fs::read_to_string(&marker).map_err(|source| Error::VaultStateIo {
      operation: "could not read the vault state ownership marker",
      path: marker.clone(),
      source,
    })?;
    if owner.trim() != root.to_string_lossy() {
      return Err(Error::VaultStateInvalid {
        reason: "vault state directory belongs to a different repository",
      });
    }
  } else {
    let existing_entry = fs::read_dir(state_dir)
      .map_err(|source| Error::VaultStateIo {
        operation: "could not inspect the vault state contents",
        path: state_dir.to_path_buf(),
        source,
      })?
      .next()
      .is_some();
    if existing_entry {
      return Err(Error::VaultStateInvalid {
        reason: "refusing to adopt an unmarked, non-empty vault state directory",
      });
    }
    fs::write(&marker, root.as_os_str().as_encoded_bytes()).map_err(|source| Error::VaultStateIo {
      operation: "could not record the vault state owner",
      path: marker.clone(),
      source,
    })?;
    set_private_file_permissions(&marker)?;
  }
  Ok(())
}

pub(super) fn set_private_permissions(path: &Path) -> Result<()> {
  #[cfg(unix)]
  {
    use PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).map_err(|source| Error::VaultStateIo {
      operation: "could not secure the vault state directory",
      path: path.to_path_buf(),
      source,
    })?;
  }
  Ok(())
}

pub(super) fn set_private_file_permissions(path: &Path) -> Result<()> {
  #[cfg(unix)]
  {
    use PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o600)).map_err(|source| Error::VaultStateIo {
      operation: "could not secure the vault state file",
      path: path.to_path_buf(),
      source,
    })?;
  }
  Ok(())
}

pub(super) fn acquire_state_lock(state_dir: &Path) -> Result<File> {
  let path = state_dir.join("vault.lock");
  if let Ok(metadata) = fs::symlink_metadata(&path)
    && metadata.file_type().is_symlink()
  {
    return Err(Error::VaultStateInvalid {
      reason: "refusing a symlinked vault state lock",
    });
  }
  let mut options = OpenOptions::new();
  options.read(true).write(true).create(true).truncate(false);
  #[cfg(unix)]
  options.mode(0o600);
  let file = options.open(&path).map_err(|source| Error::VaultStateIo {
    operation: "could not open the vault state lock",
    path: path.clone(),
    source,
  })?;
  set_private_file_permissions(&path)?;
  file.try_lock().map_err(|source| Error::VaultStateLocked { source })?;
  Ok(file)
}

pub(super) fn restore_snapshot(state_dir: &Path) -> Option<(PathBuf, String)> {
  if state_dir.as_os_str().is_empty() {
    return None;
  }
  let pointer = state_dir.join("current-launcher");
  if fs::symlink_metadata(&pointer).ok()?.file_type().is_symlink() {
    return None;
  }
  let launcher = PathBuf::from(fs::read_to_string(pointer).ok()?.trim());
  let commit = snapshot_commit(state_dir, &launcher)?;
  Some((launcher, commit))
}

pub(super) fn snapshot_commit(state_dir: &Path, launcher: &Path) -> Option<String> {
  if launcher.file_name()? != "serve-mcp.sh" || !fs::symlink_metadata(launcher).ok()?.is_file() {
    return None;
  }
  let generation = launcher.parent()?;
  if generation.parent() != Some(state_dir) || !is_generation(generation) {
    return None;
  }
  let commit = fs::read_to_string(generation.join("snapshot.commit"))
    .ok()?
    .trim()
    .to_owned();
  (matches!(commit.len(), 40 | 64) && commit.bytes().all(|digit| digit.is_ascii_hexdigit())).then_some(commit)
}

pub(super) fn generation_directories(state_dir: &Path) -> Vec<PathBuf> {
  fs::read_dir(state_dir)
    .into_iter()
    .flatten()
    .filter_map(StdResult::ok)
    .map(|entry| entry.path())
    .filter(|path| is_generation(path))
    .collect()
}

fn is_generation(path: &Path) -> bool {
  path
    .file_name()
    .and_then(|name| name.to_str())
    .is_some_and(|name| name.starts_with(configuration::MEMORY_PREFIX))
    && fs::symlink_metadata(path).is_ok_and(|metadata| metadata.is_dir())
}

pub(super) fn cleanup_new_generations(state_dir: &Path, before: &[PathBuf]) {
  for generation in generation_directories(state_dir) {
    if !before.contains(&generation) {
      let _ = make_removable(&generation);
      let _ = fs::remove_dir_all(generation);
    }
  }
}

pub(super) fn cleanup_generations(state_dir: &Path, keep: &Path) -> Result<()> {
  for generation in generation_directories(state_dir) {
    if generation != keep {
      make_removable(&generation)?;
      fs::remove_dir_all(&generation).map_err(|source| Error::VaultStateIo {
        operation: "could not remove a stale vault generation",
        path: generation,
        source,
      })?;
    }
  }
  Ok(())
}

fn make_removable(path: &Path) -> Result<()> {
  let metadata = fs::symlink_metadata(path).map_err(|source| Error::VaultStateIo {
    operation: "could not inspect stale vault state",
    path: path.to_path_buf(),
    source,
  })?;
  if !metadata.is_dir() {
    return Ok(());
  }
  #[cfg(unix)]
  {
    use PermissionsExt;
    fs::set_permissions(path, fs::Permissions::from_mode(0o700)).map_err(|source| Error::VaultStateIo {
      operation: "could not make stale vault state removable",
      path: path.to_path_buf(),
      source,
    })?;
  }
  for entry in fs::read_dir(path).map_err(|source| Error::VaultStateIo {
    operation: "could not read stale vault state",
    path: path.to_path_buf(),
    source,
  })? {
    let entry = entry.map_err(|source| Error::VaultStateIo {
      operation: "could not read a stale vault entry",
      path: path.to_path_buf(),
      source,
    })?;
    make_removable(&entry.path())?;
  }
  Ok(())
}

pub(super) fn command_exists(command: &str) -> bool {
  configuration::external_os("PATH")
    .is_some_and(|path| env::split_paths(&path).any(|directory| directory.join(command).is_file()))
}

pub(super) fn concise_error(stderr: &str, stdout: &str) -> String {
  stderr
    .lines()
    .chain(stdout.lines())
    .filter(|line| !line.trim().is_empty())
    .take(6)
    .collect::<Vec<_>>()
    .join("; ")
}

pub(super) fn validate_vault_path(path: &str) -> Result<()> {
  if path.is_empty() || path.len() > MAX_PATH_BYTES || path.contains('\0') || path.contains('\\') {
    return Err(Error::EntryPathInvalid);
  }
  let candidate = Path::new(path);
  if candidate.is_absolute()
    || candidate
      .components()
      .any(|component| !matches!(component, Component::Normal(_)))
  {
    return Err(Error::EntryPathNotRelative);
  }
  if !Path::new(path)
    .extension()
    .is_some_and(|extension| extension.eq_ignore_ascii_case("md") || extension.eq_ignore_ascii_case("markdown"))
  {
    return Err(Error::EntryPathNotMarkdown);
  }
  Ok(())
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn state_defaults_and_overrides() {
    let root = Path::new("/synthetic/repository");
    assert_eq!(
      select_state_dir(root, None, None, None).unwrap(),
      root.join(".local/state/sot/vault")
    );
    assert_eq!(
      select_state_dir(root, Some("/explicit".into()), Some("/xdg".into()), None).unwrap(),
      PathBuf::from("/explicit")
    );
    assert!(
      select_state_dir(root, None, Some("/xdg".into()), None)
        .unwrap()
        .starts_with("/xdg/sot/vault")
    );
    assert_eq!(
      select_state_dir(root, None, Some("relative".into()), None).unwrap(),
      root.join(".local/state/sot/vault")
    );
  }

  #[test]
  fn invalid_paths_keep_their_messages_and_report_codes() {
    let error = validate_vault_path("").expect_err("empty path");
    assert_eq!(error.to_string(), "entry path is invalid");
    assert_eq!(
      error.code().map(|code| code.to_string()).as_deref(),
      Some("engine::entry_path_invalid")
    );
    let error = validate_vault_path("/absolute.md").expect_err("absolute path");
    assert_eq!(error.to_string(), "entry path must be a relative vault path");
    let error = validate_vault_path("public/memory/entry.txt").expect_err("non-Markdown path");
    assert_eq!(error.to_string(), "entry path must identify a Markdown file");
  }

  #[test]
  fn existing_legacy_state_is_reused() {
    let home = env::temp_dir().join(format!("state-choice-{}", std::process::id()));
    fs::create_dir(&home).expect("create isolated home");
    let root = home.join("repository");
    let mut hasher = DefaultHasher::new();
    root.hash(&mut hasher);
    let legacy = home
      .join(".local/state/sot/vault")
      .join(format!("{:016x}", hasher.finish()));
    fs::create_dir_all(&legacy).expect("create legacy state");
    assert_eq!(
      select_state_dir(&root, None, None, Some(home.clone().into_os_string())).unwrap(),
      legacy
    );
    fs::remove_dir_all(home).expect("remove isolated home");
  }
}
