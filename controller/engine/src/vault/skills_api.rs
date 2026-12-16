use {
  super::skills::{
    self,
    SKILL_REGISTRATION_FILE,
  },
  crate::__internal::prelude::*,
  serde_json::Value,
  std::fs,
};

/// Materialize one active public skill from the broker into a new bundle directory.
///
/// # Errors
/// Returns an error when the broker response is invalid, a resource does not match its
/// manifest digest, or the destination cannot be published safely.
pub async fn materialize_skill_bundle(launcher: &Path, name: &str, destination: &Path) -> Result<PathBuf> {
  let launcher = launcher.to_path_buf();
  let name = name.to_owned();
  let destination = destination.to_path_buf();
  spawn_blocking(move || skills::materialize_public_skill_bundle(&launcher, &name, &destination))
    .await
    .map_err(|source| Error::TaskFailed {
      task: "skill materialization",
      source,
    })?
    .map_err(Error::SkillMaterialization)
}

/// Materialize one active public skill with optional refresh support.
///
/// When `refresh` is true, the existing `skill-registration.json` is checked for a
/// `snapshot_commit`; if it differs from the current snapshot, the destination is removed
/// and the bundle is re-materialized.
///
/// # Errors
/// Returns an error when the broker response is invalid, a resource does not match its
/// manifest digest, or the destination cannot be published safely.
pub async fn materialize_skill_bundle_with_refresh(
  launcher: &Path,
  name: &str,
  destination: &Path,
  refresh: bool,
) -> Result<PathBuf> {
  let launcher = launcher.to_path_buf();
  let name = name.to_owned();
  let destination = destination.to_path_buf();
  spawn_blocking(move || {
    if refresh {
      if let Err(error) = refresh_skill_bundle(&launcher, &name, &destination) {
        return Err(error.to_string());
      }
    }
    skills::materialize_public_skill_bundle(&launcher, &name, &destination)
  })
  .await
  .map_err(|source| Error::TaskFailed {
    task: "skill materialization",
    source,
  })?
  .map_err(Error::SkillMaterialization)
}

/// Selects which owner-only skill catalog a materialization request may read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OwnerSkillVisibility {
  /// Select active skills marked internal in the owner vault.
  Internal,
  /// Select active skills marked private in the owner vault.
  Private,
}

/// Materialize one explicitly selected active owner skill into a new bundle directory.
///
/// This reads through the owner vault broker and does not change client configuration or activate the bundle.
///
/// # Errors
/// Returns an error when the owner broker response is invalid, a resource does not match its manifest digest,
/// or the destination cannot be published safely.
pub async fn materialize_owner_skill_bundle(
  launcher: &Path,
  visibility: OwnerSkillVisibility,
  name: &str,
  destination: &Path,
) -> Result<PathBuf> {
  let launcher = launcher.to_path_buf();
  let name = name.to_owned();
  let destination = destination.to_path_buf();
  spawn_blocking(move || {
    let visibility = match visibility {
      OwnerSkillVisibility::Internal => "internal",
      OwnerSkillVisibility::Private => "private",
    };
    skills::materialize_owner_skill_bundle(&launcher, visibility, &name, &destination)
  })
  .await
  .map_err(|source| Error::TaskFailed {
    task: "skill materialization",
    source,
  })?
  .map_err(Error::SkillMaterialization)
}

/// Materialize one explicitly selected active owner skill with optional refresh support.
///
/// When `refresh` is true, the existing `skill-registration.json` is checked for a
/// `snapshot_commit`; if it differs from the current snapshot, the destination is removed
/// and the bundle is re-materialized.
///
/// # Errors
/// Returns an error when the owner broker response is invalid, a resource does not match its manifest digest,
/// or the destination cannot be published safely.
pub async fn materialize_owner_skill_bundle_with_refresh(
  launcher: &Path,
  visibility: OwnerSkillVisibility,
  name: &str,
  destination: &Path,
  refresh: bool,
) -> Result<PathBuf> {
  let launcher = launcher.to_path_buf();
  let name = name.to_owned();
  let destination = destination.to_path_buf();
  spawn_blocking(move || {
    let visibility = match visibility {
      OwnerSkillVisibility::Internal => "internal",
      OwnerSkillVisibility::Private => "private",
    };
    if refresh {
      if let Err(error) = refresh_skill_bundle(&launcher, &name, &destination) {
        return Err(error.to_string());
      }
    }
    skills::materialize_owner_skill_bundle(&launcher, visibility, &name, &destination)
  })
  .await
  .map_err(|source| Error::TaskFailed {
    task: "skill materialization",
    source,
  })?
  .map_err(Error::SkillMaterialization)
}

/// Reads the existing registration file and re-materializes if the snapshot commit has changed.
fn refresh_skill_bundle(launcher: &Path, _name: &str, destination: &Path) -> Result<()> {
  let registration_path = destination.join(SKILL_REGISTRATION_FILE);
  let stored_commit = if registration_path.exists() {
    let contents = fs::read_to_string(&registration_path).map_err(|source| Error::SkillRegistrationRead {
      path: registration_path.clone(),
      source,
    })?;
    let record: Value = serde_json::from_str(&contents).map_err(|source| Error::SkillRegistrationInvalid {
      path: registration_path.clone(),
      source,
    })?;
    record.get("snapshot_commit").and_then(Value::as_str).map(str::to_owned)
  } else {
    None
  };

  let current_commit = current_snapshot_commit(launcher).ok_or(Error::SkillSnapshotCommitMissing)?;

  if stored_commit.as_deref() != Some(&current_commit) && destination.exists() {
    fs::remove_dir_all(destination).map_err(|source| Error::SkillBundleRemove {
      path: destination.to_path_buf(),
      source,
    })?;
  }
  Ok(())
}

/// Reads the current snapshot commit from the generation directory next to the launcher.
fn current_snapshot_commit(launcher: &Path) -> Option<String> {
  let generation = launcher.parent()?;
  let commit = fs::read_to_string(generation.join("snapshot.commit"))
    .ok()?
    .trim()
    .to_owned();
  (matches!(commit.len(), 40 | 64) && commit.bytes().all(|digit| digit.is_ascii_hexdigit())).then_some(commit)
}

#[cfg(test)]
mod tests {
  use super::*;

  fn write_registration(destination: &Path, commit: &str) {
    let registration = serde_json::json!({
      "skill_id": "skill-test-bundle",
      "name": "test-bundle",
      "visibility": "public",
      "snapshot_commit": commit,
      "resources": []
    });
    fs::write(
      destination.join(SKILL_REGISTRATION_FILE),
      serde_json::to_vec_pretty(&registration).unwrap(),
    )
    .expect("write registration file");
  }

  #[test]
  fn refresh_keeps_destination_when_commit_matches() {
    let base = temp_dir().join(format!("sot-refresh-match-{}", std::process::id()));
    let generation = base.join(format!("{}gen", configuration::MEMORY_PREFIX));
    create_dir_all(generation.join("source/library")).expect("create generation dirs");
    write(generation.join("snapshot.commit"), "a".repeat(40)).expect("write commit");
    let launcher = generation.join("serve-mcp.sh");
    write(&launcher, "#!/bin/sh\n").expect("write launcher");
    set_permissions(&launcher, Permissions::from_mode(0o700)).expect("make launcher executable");

    let destination = base.join("test-bundle");
    create_dir_all(&destination).expect("create destination");
    write_registration(&destination, &"a".repeat(40));

    let result = refresh_skill_bundle(&launcher, "test-bundle", &destination);
    assert!(result.is_ok(), "refresh succeeds when commit matches");
    assert!(destination.exists(), "destination is not removed when commit matches");
    remove_dir_all(base).expect("cleanup");
  }

  #[test]
  fn refresh_removes_destination_when_commit_changes() {
    let base = temp_dir().join(format!("sot-refresh-change-{}", std::process::id()));
    let generation = base.join(format!("{}gen", configuration::MEMORY_PREFIX));
    create_dir_all(generation.join("source/library")).expect("create generation dirs");
    write(generation.join("snapshot.commit"), "b".repeat(40)).expect("write new commit");
    let launcher = generation.join("serve-mcp.sh");
    write(&launcher, "#!/bin/sh\n").expect("write launcher");
    set_permissions(&launcher, Permissions::from_mode(0o700)).expect("make launcher executable");

    let destination = base.join("test-bundle");
    create_dir_all(&destination).expect("create destination");
    write_registration(&destination, &"a".repeat(40)); // old commit
    write(destination.join("SKILL.md"), b"old content").expect("write old content");

    let result = refresh_skill_bundle(&launcher, "test-bundle", &destination);
    assert!(result.is_ok(), "refresh succeeds when commit changes");
    assert!(!destination.exists(), "destination is removed when commit changes");
    remove_dir_all(base).expect("cleanup");
  }

  #[test]
  fn refresh_without_existing_registration_removes_destination() {
    let base = temp_dir().join(format!("sot-refresh-no-reg-{}", std::process::id()));
    let generation = base.join(format!("{}gen", configuration::MEMORY_PREFIX));
    create_dir_all(generation.join("source/library")).expect("create generation dirs");
    write(generation.join("snapshot.commit"), "a".repeat(40)).expect("write commit");
    let launcher = generation.join("serve-mcp.sh");
    write(&launcher, "#!/bin/sh\n").expect("write launcher");
    set_permissions(&launcher, Permissions::from_mode(0o700)).expect("make launcher executable");

    let destination = base.join("test-bundle");
    create_dir_all(&destination).expect("create destination");
    write(destination.join("SKILL.md"), b"old content").expect("write old content");

    let result = refresh_skill_bundle(&launcher, "test-bundle", &destination);
    assert!(result.is_ok(), "refresh without registration file is OK");
    assert!(
      !destination.exists(),
      "destination is removed without registration file"
    );
    remove_dir_all(base).expect("cleanup");
  }
}
