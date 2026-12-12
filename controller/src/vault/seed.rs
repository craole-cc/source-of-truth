//! Install the published public starter entries without replacing vault files.

use {
  super::starter_manifest::ENTRIES,
  crate::__internal::prelude::*,
};

/// Adds missing starter files. Existing files are never replaced.
pub(super) fn install(root: &Path) -> StdResult<(usize, usize), String> {
  check_id_conflicts(root)?;
  let root = File::open(root).map_err(|error| format!("Could not open vault: {error}"))?;
  let mut added = 0;
  let mut existing = 0;
  for (path, content) in ENTRIES {
    let (parent, name) = path.rsplit_once('/').ok_or("Invalid starter path")?;
    let mut directory = root.try_clone().map_err(|error| error.to_string())?;
    for part in parent.split('/') {
      match mkdirat(
        &directory,
        part,
        Mode::RUSR | Mode::WUSR | Mode::XUSR | Mode::RGRP | Mode::XGRP | Mode::ROTH | Mode::XOTH,
      ) {
        Ok(()) | Err(Errno::EXIST) => {}
        Err(error) => {
          return Err(format!(
            "Could not create starter directory {parent}: {error}; {added} entries were added."
          ));
        }
      }
      directory = openat(
        &directory,
        part,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
      )
      .map(File::from)
      .map_err(|error| {
        format!("Could not safely open starter directory {parent}: {error}; {added} entries were added.")
      })?;
    }
    let mut random = [0; 16];
    getrandom(&mut random).map_err(|error| format!("Could not prepare starter entry: {error}"))?;
    let temp = format!(".sot-seed-{:032x}.tmp", u128::from_ne_bytes(random));
    let mut file = openat(
      &directory,
      temp.as_str(),
      OFlags::WRONLY | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC,
      Mode::RUSR | Mode::WUSR | Mode::RGRP | Mode::ROTH,
    )
    .map(File::from)
    .map_err(|error| format!("Could not create starter entry {path}: {error}; {added} entries were added."))?;
    if let Err(error) = file.write_all(content.as_bytes()) {
      let _ = unlinkat(&directory, temp.as_str(), AtFlags::empty());
      return Err(format!(
        "Could not write starter entry {path}: {error}; {added} entries were added."
      ));
    }
    match renameat_with(&directory, temp.as_str(), &directory, name, RenameFlags::NOREPLACE) {
      Ok(()) => added += 1,
      Err(Errno::EXIST) => {
        existing += 1;
        let _ = unlinkat(&directory, temp.as_str(), AtFlags::empty());
      }
      Err(error) => {
        let _ = unlinkat(&directory, temp.as_str(), AtFlags::empty());
        return Err(format!(
          "Could not publish starter entry {path}: {error}; {added} entries were added."
        ));
      }
    }
  }
  Ok((added, existing))
}

// Reject a starter ID already used elsewhere before publishing any new entries.
fn check_id_conflicts(root: &Path) -> StdResult<(), String> {
  let mut missing = HashMap::new();
  for (path, content) in ENTRIES {
    match symlink_metadata(root.join(path)) {
      Ok(_) => continue,
      Err(error) if error.kind() == ErrorKind::NotFound => {}
      Err(error) => return Err(format!("Could not check starter path {path}: {error}")),
    }
    let id = entry_id(content).ok_or_else(|| format!("Starter entry {path} has no ID"))?;
    missing.insert(id.to_owned(), *path);
  }
  inspect_ids(root, root, &missing)
}

fn inspect_ids(root: &Path, directory: &Path, missing: &HashMap<String, &str>) -> StdResult<(), String> {
  for entry in read_dir(directory).map_err(|error| format!("Could not inspect {}: {error}", directory.display()))? {
    let entry = entry.map_err(|error| format!("Could not inspect {}: {error}", directory.display()))?;
    let path = entry.path();
    let relative = path.strip_prefix(root).map_err(|error| error.to_string())?;
    let metadata = symlink_metadata(&path).map_err(|error| format!("Could not inspect {}: {error}", path.display()))?;
    if metadata.file_type().is_symlink() {
      continue;
    }
    if metadata.is_dir() {
      let name = entry.file_name();
      let name = name.to_string_lossy();
      let numbered_backup = name
        .strip_prefix("sot-backup-")
        .is_some_and(|suffix| !suffix.is_empty() && suffix.bytes().all(|byte| byte.is_ascii_digit()));
      if directory == root && (name == ".git" || name == ".meta" || name == "sot-backup" || numbered_backup) {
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
      let content = read_to_string(&path).map_err(|error| format!("Could not inspect {}: {error}", path.display()))?;
      if let Some(id) = entry_id(&content)
        && let Some(starter) = missing.get(id)
      {
        return Err(format!(
          "Starter entry {starter} has ID {id}, which is already used by {}. No starter entries were added.",
          relative.display()
        ));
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

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn seeds_idempotently_without_overwriting_existing_entries() {
    let mut random = [0; 16];
    getrandom(&mut random).unwrap();
    let root = temp_dir().join(format!("sot-seed-test-{:032x}", u128::from_ne_bytes(random)));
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
    let root = temp_dir().join(format!("sot-seed-conflict-{:032x}", u128::from_ne_bytes(random)));
    create_dir_all(root.join("private/memory")).unwrap();
    std::fs::write(
      root.join("private/memory/existing.md"),
      "---\nid: rule-rust-core\n---\n",
    )
    .unwrap();
    assert!(install(&root).unwrap_err().contains("already used"));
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
        path.starts_with("public/") && Path::new(path).extension().is_some_and(|extension| extension == "md"),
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
    let root = temp_dir().join(format!("sot-seed-test-{:032x}", u128::from_ne_bytes(random)));
    let outside = root.join("outside");
    create_dir_all(root.join("vault/public")).unwrap();
    create_dir_all(&outside).unwrap();
    std::os::unix::fs::symlink(&outside, root.join("vault/public/rules")).unwrap();
    assert!(install(&root.join("vault")).is_err());
    assert_eq!(read_dir(&outside).unwrap().count(), 0);
    std::fs::remove_dir_all(root).unwrap();
  }
}
