//! Install the embedded starter entries — public rules and skills plus the
//! internal help subset — without replacing vault files.

use {
  super::starter_manifest::ENTRIES,
  crate::__internal::prelude::*,
};

/// Adds missing starter files. Existing files are never replaced.
pub(super) fn install(root: &Path) -> Result<(usize, usize)> {
  check_id_conflicts(root)?;
  let root = File::open(root).map_err(|source| Error::SeedIo {
    operation: "could not open vault",
    path: root.to_path_buf(),
    added: 0,
    source,
  })?;
  let mut added = 0;
  let mut existing = 0;
  for (path, content) in ENTRIES {
    let (parent, name) = path
      .rsplit_once('/')
      .ok_or_else(|| Error::SeedInvalidPath { path: (*path).into() })?;
    let mut directory = root.try_clone().map_err(|source| Error::SeedIo {
      operation: "could not duplicate vault handle",
      path: PathBuf::from(path),
      added,
      source,
    })?;
    for part in parent.split('/') {
      match mkdirat(
        &directory,
        part,
        Mode::RUSR | Mode::WUSR | Mode::XUSR | Mode::RGRP | Mode::XGRP | Mode::ROTH | Mode::XOTH,
      ) {
        Ok(()) | Err(Errno::EXIST) => {}
        Err(error) => {
          return Err(Error::SeedFilesystem {
            operation: "could not create starter directory",
            path: parent.into(),
            added,
            source: error,
          });
        }
      }
      directory = openat(
        &directory,
        part,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
      )
      .map(File::from)
      .map_err(|source| Error::SeedFilesystem {
        operation: "could not safely open starter directory",
        path: parent.into(),
        added,
        source,
      })?;
    }
    let mut random = [0; 16];
    getrandom(&mut random).map_err(|source| Error::SeedRandom { added, source })?;
    let temp = format!(".seed-{:032x}.tmp", u128::from_ne_bytes(random));
    let mut file = openat(
      &directory,
      temp.as_str(),
      OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC,
      Mode::RUSR | Mode::WUSR | Mode::RGRP | Mode::ROTH,
    )
    .map(File::from)
    .map_err(|source| Error::SeedFilesystem {
      operation: "could not create starter entry",
      path: (*path).into(),
      added,
      source,
    })?;
    if let Err(error) = file.write_all(content.as_bytes()) {
      let failure = Error::SeedIo {
        operation: "could not write starter entry",
        path: PathBuf::from(path),
        added,
        source: error,
      };
      return Err(cleanup_failure(&directory, &temp, parent, added, failure));
    }
    match renameat_with(&directory, temp.as_str(), &directory, name, RenameFlags::NOREPLACE) {
      Ok(()) => added += 1,
      Err(Errno::EXIST) => {
        existing += 1;
        unlinkat(&directory, temp.as_str(), AtFlags::empty()).map_err(|source| Error::SeedCleanup {
          temporary: format!("{parent}/{temp}"),
          added,
          source,
        })?;
      }
      Err(error) => {
        let failure = Error::SeedFilesystem {
          operation: "could not publish starter entry",
          path: (*path).into(),
          added,
          source: error,
        };
        return Err(cleanup_failure(&directory, &temp, parent, added, failure));
      }
    }
  }
  Ok((added, existing))
}

fn cleanup_failure(directory: &File, temp: &str, parent: &str, added: usize, failure: Error) -> Error {
  match unlinkat(directory, temp, AtFlags::empty()) {
    Ok(()) => failure,
    Err(cleanup) => Error::SeedCleanupAfterError {
      temporary: format!("{parent}/{temp}"),
      added,
      cleanup,
      source: Box::new(failure),
    },
  }
}

// Reject a starter ID already used elsewhere before publishing any new entries.
fn check_id_conflicts(root: &Path) -> Result<()> {
  let mut missing = HashMap::new();
  for (path, content) in ENTRIES {
    match symlink_metadata(root.join(path)) {
      Ok(_) => continue,
      Err(error) if error.kind() == ErrorKind::NotFound => {}
      Err(source) => {
        return Err(Error::SeedIo {
          operation: "could not check starter path",
          path: root.join(path),
          added: 0,
          source,
        });
      }
    }
    let id = entry_id(content).ok_or_else(|| Error::SeedMissingId { path: (*path).into() })?;
    missing.insert(id.to_owned(), *path);
  }
  inspect_ids(root, root, &missing)
}

fn inspect_ids(root: &Path, directory: &Path, missing: &HashMap<String, &str>) -> Result<()> {
  let inspect_error = |source| Error::SeedIo {
    operation: "could not inspect vault",
    path: directory.to_path_buf(),
    added: 0,
    source,
  };
  for entry in read_dir(directory).map_err(inspect_error)? {
    let entry = entry.map_err(inspect_error)?;
    let path = entry.path();
    let relative = path.strip_prefix(root).map_err(|source| Error::SeedRelativePath {
      path: path.clone(),
      source,
    })?;
    let metadata = symlink_metadata(&path).map_err(|source| Error::SeedIo {
      operation: "could not inspect path",
      path: path.clone(),
      added: 0,
      source,
    })?;
    if metadata.file_type().is_symlink() {
      continue;
    }
    if metadata.is_dir() {
      let name = entry.file_name();
      let name = name.to_string_lossy();
      let legacy_prefix = format!("{}-", configuration::LEGACY_BACKUP_DIR_NAME);
      let current_prefix = format!("{}-", configuration::BACKUP_DIR_NAME);
      let numbered_backup = name
        .strip_prefix(current_prefix.as_str())
        .or_else(|| name.strip_prefix(legacy_prefix.as_str()))
        .is_some_and(|suffix| !suffix.is_empty() && suffix.bytes().all(|byte| byte.is_ascii_digit()));
      if directory == root
        && (name == ".git"
          || name == ".meta"
          || name == configuration::LEGACY_BACKUP_DIR_NAME
          || name == configuration::BACKUP_DIR_NAME
          || numbered_backup)
      {
        continue;
      }
      if relative == Path::new("public/_templates")
        || relative.parent() == Some(Path::new("public/skills"))
        || relative.parent() == Some(Path::new("internal/skills"))
        || relative.parent() == Some(Path::new("private/skills"))
      {
        continue;
      }
      inspect_ids(root, &path, missing)?;
    } else if metadata.is_file() && path.extension().is_some_and(|extension| extension == "md") {
      let content = read_to_string(&path).map_err(|source| Error::SeedIo {
        operation: "could not inspect entry",
        path: path.clone(),
        added: 0,
        source,
      })?;
      if let Some(id) = entry_id(&content)
        && let Some(starter) = missing.get(id)
      {
        return Err(Error::SeedIdConflict {
          starter: (*starter).into(),
          id: id.into(),
          existing: relative.to_path_buf(),
        });
      }
    }
  }
  Ok(())
}

fn entry_id(content: &str) -> Option<&str> {
  let mut lines = content.lines();
  if lines.next()?.trim() != "---" {
    return None;
  }
  for line in lines {
    let line = line.trim();
    if line == "---" {
      break;
    }
    if let Some(value) = line.strip_prefix("id:") {
      return Some(value.trim().trim_matches(['\"', '\'']));
    }
  }
  None
}

/// Install the embedded starter set without replacing existing entries.
///
/// # Errors
/// Returns an error when the vault cannot be inspected or an entry cannot be installed safely.
pub fn seed_starter_vault(path: &Path) -> Result<(usize, usize)> {
  install(path)
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn inaccessible_vault_preserves_the_filesystem_cause() {
    let mut random = [0; 16];
    getrandom(&mut random).unwrap();
    let missing = temp_dir().join(format!("seed-missing-{:032x}", u128::from_ne_bytes(random)));
    let error = install(&missing).unwrap_err();
    assert!(matches!(&error, Error::SeedIo { added: 0, .. }));
    assert!(std::error::Error::source(&error).is_some());
  }

  #[test]
  fn cleanup_failure_preserves_the_original_failure_and_progress() {
    let mut random = [0; 16];
    getrandom(&mut random).unwrap();
    let root = temp_dir().join(format!("seed-cleanup-test-{:032x}", u128::from_ne_bytes(random)));
    create_dir_all(&root).unwrap();
    let directory = File::open(&root).unwrap();
    let original = Error::SeedInvalidPath {
      path: "synthetic".into(),
    };
    let error = cleanup_failure(&directory, "no-such-owned-temp-file", "public/rules", 3, original);
    assert!(
      matches!(&error, Error::SeedCleanupAfterError { added: 3, source, .. } if (source.as_ref() as &dyn StdError).downcast_ref::<Error>().is_some_and(|cause| matches!(cause, Error::SeedInvalidPath { .. })))
    );
    assert!(std::error::Error::source(&error).is_some());
    std::fs::remove_dir(&root).unwrap();
  }

  #[test]
  fn seeds_idempotently_without_overwriting_existing_entries() {
    let mut random = [0; 16];
    getrandom(&mut random).unwrap();
    let root = temp_dir().join(format!("seed-test-{:032x}", u128::from_ne_bytes(random)));
    create_dir_all(root.join("public/skills")).unwrap();
    std::fs::write(root.join("public/skills/commit-messages.md"), "my content").unwrap();
    let (added, existing) = install(&root).unwrap();
    assert_eq!(added, ENTRIES.len() - 1);
    assert_eq!(existing, 1);
    assert_eq!(
      std::fs::read_to_string(root.join("public/skills/commit-messages.md")).unwrap(),
      "my content"
    );
    assert_eq!(install(&root).unwrap(), (0, ENTRIES.len()));
    std::fs::remove_dir_all(root).unwrap();
  }

  #[test]
  fn refuses_duplicate_ids_before_adding_files() {
    let mut random = [0; 16];
    getrandom(&mut random).unwrap();
    let root = temp_dir().join(format!("seed-conflict-{:032x}", u128::from_ne_bytes(random)));
    create_dir_all(root.join("private/memory")).unwrap();
    std::fs::write(
      root.join("private/memory/existing.md"),
      "---\nid: rule-rust-core\n---\n",
    )
    .unwrap();
    assert!(matches!(install(&root), Err(Error::SeedIdConflict { .. })));
    assert!(!root.join("public").exists());
    std::fs::remove_dir_all(root).unwrap();
  }

  #[test]
  fn starter_manifest_has_unique_paths_and_valid_frontmatter() {
    let mut paths = std::collections::HashSet::new();
    let mut ids = std::collections::HashSet::new();
    assert_ne!(ENTRIES, []);
    for (path, content) in ENTRIES {
      assert!(
        (path.starts_with("public/") || path.starts_with("internal/"))
          && Path::new(path).extension().is_some_and(|extension| extension == "md"),
        "invalid path: {path}"
      );
      assert!(paths.insert(*path), "duplicate path: {path}");
      let header = content
        .strip_prefix("---\n")
        .expect("front matter opens on the first line");
      let (header, _) = header
        .split_once("\n---\n")
        .expect("front matter has a closing delimiter");
      let parsed: serde_yaml::Value = serde_yaml::from_str(header).expect("front matter must parse as YAML");
      let id = parsed
        .get("id")
        .and_then(serde_yaml::Value::as_str)
        .expect("entry must have a string ID");
      assert!(!id.is_empty(), "empty ID: {path}");
      assert!(ids.insert(id.to_owned()), "duplicate starter ID: {id}");
    }
  }

  #[cfg(unix)]
  #[test]
  fn refuses_a_symlinked_starter_directory() {
    let mut random = [0; 16];
    getrandom(&mut random).unwrap();
    let root = temp_dir().join(format!("seed-test-{:032x}", u128::from_ne_bytes(random)));
    let outside = root.join("outside");
    create_dir_all(root.join("vault/public")).unwrap();
    create_dir_all(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, root.join("vault/public/rules")).unwrap();
    assert!(install(&root.join("vault")).is_err());
    assert_eq!(read_dir(&outside).unwrap().count(), 0);
    std::fs::remove_dir_all(root).unwrap();
  }
}
