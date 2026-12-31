#[allow(unused_imports)]
#[rustfmt::skip]
use crate::__internal::prelude::*;
use rustix::fs::{
  mkdirat,
  openat,
};
#[cfg(target_os = "linux")]
use std::os::fd::AsRawFd;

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
        .map_err(|error| Error::CommandSpawn {
          command: "git",
          path: path.to_path_buf(),
          source: error,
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
    .map_err(|error| Error::CommandSpawn {
      command: "git",
      path: path.to_path_buf(),
      source: error,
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
      .map_err(|error| Error::CommandSpawn {
        command: "git",
        path: path.to_path_buf(),
        source: error,
      })?;
    if !output.status.success() {
      return Err(Error::CommandFailed {
        command: "git",
        path: path.to_path_buf(),
        status: output.status,
        output: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
      });
    }
  }
  let mut commit = Command::new("git");
  let user_name = format!("user.name={}", configuration::APP_NAME);
  let user_email = format!("user.email={}@localhost", configuration::APP_SLUG);
  commit
    .args([
      "-c",
      user_name.as_str(),
      "-c",
      user_email.as_str(),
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
  let output = commit.current_dir(path).output().map_err(|error| Error::CommandSpawn {
    command: "git",
    path: path.to_path_buf(),
    source: error,
  })?;
  if !output.status.success() {
    return Err(Error::CommandFailed {
      command: "git",
      path: path.to_path_buf(),
      status: output.status,
      output: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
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
    if directory.ends_with("/skills") {
      continue;
    }
    let marker = PathBuf::from(directory).join(".gitkeep");
    let marker_path = path.join(&marker);
    let mut marker_options = OpenOptions::new();
    marker_options.write(true).create_new(true);
    #[cfg(unix)]
    marker_options.mode(0o600);
    match marker_options.open(&marker_path) {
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

const BACKUP_DIRECTORY: &str = configuration::BACKUP_DIR_NAME;
const VISIBILITY_DIRECTORIES: [&str; 3] = ["public", "internal", "private"];

/// What adoption would move out of a repository, counted without changing anything.
pub(super) struct AdoptionInventory {
  pub(super) root_directory: File,
  pub(super) top_level: Vec<DirEntry>,
  pub(super) backup_path: Option<PathBuf>,
  pub(super) files: u64,
  pub(super) directories: u64,
  pub(super) symlinks: u64,
  pub(super) bytes: u64,
}

/// Identity and metadata captured for one entry at inventory time.
///
/// Adoption re-snapshots before moving each top-level entry; any observed difference fails
/// closed. Same-filesystem rename keeps the complete entry intact, even if a concurrent writer
/// changes it after the last check.
#[derive(Clone, PartialEq, Eq)]
pub(super) struct EntryFingerprint {
  relative: PathBuf,
  kind: u8,
  device: u64,
  inode: u64,
  mode: u32,
  length: u64,
  modified_seconds: i64,
  modified_nanos: i64,
  link_target: Option<PathBuf>,
}

struct AdoptionCounts {
  files: u64,
  directories: u64,
  symlinks: u64,
  bytes: u64,
}

/// Inventories the existing material adoption would back up, without changing anything.
///
/// The preview inspects only top-level entry metadata and root-file contents. Directory children
/// are not traversed; whole directory trees move atomically into the backup.
pub(super) fn adoption_inventory(path: &Path) -> Result<AdoptionInventory> {
  let (top_level, root_directory) = validate_adoption_target(path)?;
  let mut counts = AdoptionCounts {
    files: 0,
    directories: 0,
    symlinks: 0,
    bytes: 0,
  };
  for entry in &top_level {
    inventory_entry(&entry.path(), true, &mut counts)?;
  }
  Ok(AdoptionInventory {
    root_directory,
    backup_path: if top_level.is_empty() {
      None
    } else {
      Some(next_backup_path(path))
    },
    top_level,
    files: counts.files,
    directories: counts.directories,
    symlinks: counts.symlinks,
    bytes: counts.bytes,
  })
}

/// Adopts the existing Git repository at `path` as a vault.
///
/// Every top-level entry except `.git` and earlier numbered backup folders is moved into the first free
/// backup folder inside the repository using same-filesystem renames, including hidden
/// and runtime entries and incomplete legacy
/// `public`/`internal`/`private` directories. A repository that already has the complete vault
/// layout is refused instead (see `validate_adoption_target`). Renames preserve bytes, modes,
/// ownership, timestamps, extended attributes, and symlink targets. Each entry is first
/// renamed into the backup under a quarantine name, its moved tree is fingerprinted through
/// opened directory handles and compared with the fingerprint taken just before the rename,
/// and only then does it take its final backup name; a mismatch renames it back where safe.
/// No originals are recursively deleted, so partial failure leaves already-moved entries
/// recoverable in the backup. The preview digest binds top-level metadata and root-file
/// contents; nested contents inside a moved directory are preserved by the rename but are
/// bound only from the fingerprint taken at adoption time. Nothing is staged, committed, or
/// pushed.
///
/// Returns the backup folder, or none when the repository had nothing to move.
pub(super) fn adopt_existing_repository(path: &Path, expected_digest: Option<[u8; 32]>) -> Result<Option<PathBuf>> {
  let inventory = adoption_inventory(path)?;
  let expected_digest = expected_digest.ok_or_else(|| {
    Error::InvalidVaultSetup("adopting an existing repository requires a matching preview confirmation".into())
  })?;
  let actual_digest = adoption_content_digest(&inventory.top_level, path)?;
  if actual_digest != expected_digest {
    return Err(Error::InvalidVaultSetup(format!(
      "the repository at {} changed after its adoption preview; no entries were moved",
      path.display()
    )));
  }
  if inventory.top_level.is_empty() {
    scaffold_vault(path)?;
    validate_scaffold(path)?;
    return Ok(None);
  }
  let backup = inventory
    .backup_path
    .clone()
    .ok_or_else(|| Error::InvalidVaultSetup("adoption found files to back up but no backup folder".into()))?;
  let root_directory = &inventory.root_directory;
  let backup_name = backup
    .file_name()
    .ok_or_else(|| Error::InvalidVaultSetup("backup path has no final directory name".into()))?;
  mkdirat(root_directory, backup_name, Mode::RUSR | Mode::WUSR | Mode::XUSR)
    .map_err(|error| Error::file("could not create vault backup directory", &backup, error.into()))?;
  let backup_directory = File::from(
    openat(
      root_directory,
      backup_name,
      OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
      Mode::empty(),
    )
    .map_err(|error| Error::file("could not open vault backup directory", &backup, error.into()))?,
  );
  quarantine_entries_into_backup(root_directory, &backup_directory, &inventory.top_level, &backup)?;
  scaffold_vault(path).map_err(|error| {
    Error::InvalidVaultSetup(format!(
      "the verified backup at {} is intact, but creating the vault layout failed: {error}",
      backup.display()
    ))
  })?;
  validate_scaffold(path).map_err(|error| {
    Error::InvalidVaultSetup(format!(
      "the verified backup at {} is intact, but the vault layout is incomplete: {error}",
      backup.display()
    ))
  })?;
  Ok(Some(backup))
}

/// Moves each top-level entry through quarantine into the backup.
///
/// One entry at a time: fingerprint through opened handles, rename to a quarantine name,
/// fingerprint the moved tree the same way, then rename to the final backup name. A mismatch
/// renames the entry back to its original name where safe; otherwise it stays recoverable
/// under its quarantine name in the backup and the error says where.
fn quarantine_entries_into_backup(
  root_directory: &File,
  backup_directory: &File,
  top_level: &[DirEntry],
  backup: &Path,
) -> Result<()> {
  for (index, entry) in top_level.iter().enumerate() {
    let name = entry.file_name();
    let mut expected = Vec::new();
    fingerprint_tree_at(root_directory, &name, Path::new(&name), &mut expected).map_err(|error| {
      Error::InvalidVaultSetup(format!(
        "{} changed during adoption ({error}); entries not yet moved were left unchanged and the backup at {} is intact",
        entry.path().display(),
        backup.display()
      ))
    })?;
    // Quarantine first: the entry lands at a reservation-only name inside the private backup
    // before it earns its final backup name, so a mismatch can still be undone by one rename.
    let quarantine_name = format!(".quarantine-{index}");
    renameat_with(
      root_directory,
      &name,
      backup_directory,
      quarantine_name.as_str(),
      RenameFlags::NOREPLACE,
    )
    .map_err(|error| {
      Error::InvalidVaultSetup(format!(
        "the backup at {} is intact, but moving {} into it failed: {error}; already moved entries remain recoverable there",
        backup.display(),
        entry.path().display()
      ))
    })?;
    let mut moved = Vec::new();
    let comparison = fingerprint_tree_at(
      backup_directory,
      std::ffi::OsStr::new(quarantine_name.as_str()),
      Path::new(&name),
      &mut moved,
    );
    if comparison.is_err() || moved != expected {
      let quarantined = backup.join(&quarantine_name);
      return Err(
        match renameat_with(
          backup_directory,
          quarantine_name.as_str(),
          root_directory,
          &name,
          RenameFlags::NOREPLACE,
        ) {
          Ok(()) => Error::InvalidVaultSetup(format!(
            "{} changed during adoption; it was restored to its original location, entries not yet moved were left unchanged, and the backup at {} is intact",
            entry.path().display(),
            backup.display()
          )),
          Err(restore_error) => Error::InvalidVaultSetup(format!(
            "{} changed during adoption and could not be restored ({restore_error}); it remains recoverable in the backup at {}, and entries not yet moved were left unchanged",
            entry.path().display(),
            quarantined.display()
          )),
        },
      );
    }
    renameat_with(
      backup_directory,
      quarantine_name.as_str(),
      backup_directory,
      &name,
      RenameFlags::NOREPLACE,
    )
    .map_err(|error| {
      Error::InvalidVaultSetup(format!(
        "{} was verified in quarantine but could not take its backup name: {error}; it remains recoverable at {}",
        entry.path().display(),
        backup.join(&quarantine_name).display()
      ))
    })?;
  }
  Ok(())
}

fn validate_adoption_target(path: &Path) -> Result<(Vec<DirEntry>, File)> {
  let original_metadata = match symlink_metadata(path) {
    Ok(metadata) if !metadata.file_type().is_symlink() && metadata.is_dir() => metadata,
    Ok(_) => return Err(Error::VaultSetupTargetExists(path.to_path_buf())),
    Err(error) => return Err(Error::file("could not inspect vault target", path, error)),
  };
  let output = Command::new("git")
    .args(["rev-parse", "--show-toplevel"])
    .current_dir(path)
    .output()
    .map_err(|error| Error::CommandSpawn {
      command: "git",
      path: path.to_path_buf(),
      source: error,
    })?;
  if !output.status.success() {
    return Err(Error::InvalidVaultSetup(
      "the selected folder is not a Git repository; choose the repository root to adopt it".into(),
    ));
  }
  let root = PathBuf::from(String::from_utf8_lossy(&output.stdout).trim().to_owned())
    .canonicalize()
    .map_err(|error| Error::file("could not resolve Git root", path, error))?;
  let resolved = path
    .canonicalize()
    .map_err(|error| Error::file("could not resolve vault path", path, error))?;
  if root != resolved {
    return Err(Error::InvalidVaultSetup(
      "the selected folder must be the Git repository root".into(),
    ));
  }
  validate_config_outside(&resolved, None)?;
  let staged = Command::new("git")
    .args(["diff", "--cached", "--quiet"])
    .current_dir(path)
    .status()
    .map_err(|error| Error::CommandSpawn {
      command: "git",
      path: path.to_path_buf(),
      source: error,
    })?;
  if !staged.success() {
    return Err(Error::InvalidVaultSetup(
      "refusing to adopt a repository with staged changes; commit or unstage them first".into(),
    ));
  }
  let root_directory = open_directory_nofollow(path)?;
  let opened_metadata = root_directory
    .metadata()
    .map_err(|error| Error::file("could not inspect opened repository root", path, error))?;
  let (original_device, original_inode, _, _) = unix_identity(&original_metadata);
  let (opened_device, opened_inode, _, _) = unix_identity(&opened_metadata);
  if (original_device, original_inode) != (opened_device, opened_inode) {
    return Err(Error::InvalidVaultSetup(format!(
      "the repository at {} changed during adoption preview",
      path.display()
    )));
  }
  let root_view = directory_handle_path(&root_directory, path);
  for directory in VISIBILITY_DIRECTORIES {
    let folder = root_view.join(directory);
    match symlink_metadata(&folder) {
      Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {}
      Ok(_) => {
        return Err(Error::InvalidVaultSetup(format!(
          "{directory} exists but is not a directory"
        )));
      }
      Err(error) if error.kind() == ErrorKind::NotFound => {}
      Err(error) => {
        return Err(Error::file(
          "could not inspect vault visibility directory",
          &folder,
          error,
        ));
      }
    }
  }
  if has_complete_vault_layout(&root_view) {
    return Err(Error::InvalidVaultSetup(format!(
      "{} already contains a complete {} vault layout (public/, internal/, and private/ with memory, rules, and skills); open the existing vault instead of adopting it",
      path.display(),
      configuration::APP_NAME
    )));
  }
  movable_entries(&root_view).map(|entries| (entries, root_directory))
}

pub(super) fn validate_config_outside(path: &Path, explicit_config: Option<&Path>) -> Result<()> {
  for config in [explicit_config.map(Path::to_path_buf), config_path()]
    .into_iter()
    .flatten()
  {
    let mut candidate = if config.is_absolute() {
      config
    } else {
      std::env::current_dir()
        .map_err(|error| Error::io("could not resolve the vault configuration path", error))?
        .join(config)
    };
    let mut suffix = Vec::new();
    loop {
      match symlink_metadata(&candidate) {
        Ok(_) => {
          let mut resolved = candidate
            .canonicalize()
            .map_err(|error| Error::file("could not resolve vault config path", &candidate, error))?;
          for component in suffix.iter().rev() {
            resolved.push(component);
          }
          if resolved.starts_with(path) {
            return Err(Error::InvalidVaultSetup(format!(
              "the selected {} config file {} is inside the repository; move it outside before adoption",
              configuration::APP_NAME,
              resolved.display()
            )));
          }
          break;
        }
        Err(error) if error.kind() == ErrorKind::NotFound => {
          let part = candidate.file_name().ok_or_else(|| {
            Error::InvalidVaultSetup(format!(
              "could not resolve the selected {} config path",
              configuration::APP_NAME
            ))
          })?;
          suffix.push(part.to_os_string());
          candidate.pop();
        }
        Err(error) => return Err(Error::file("could not inspect vault config path", &candidate, error)),
      }
    }
  }
  Ok(())
}

/// Whether every visibility directory and area directory of the vault scaffold already exists.
fn has_complete_vault_layout(path: &Path) -> bool {
  fn is_real_directory(folder: &Path) -> bool {
    symlink_metadata(folder).is_ok_and(|metadata| metadata.is_dir() && !metadata.file_type().is_symlink())
  }
  VISIBILITY_DIRECTORIES.iter().all(|visibility| {
    let base = path.join(visibility);
    is_real_directory(&base)
      && ["memory", "rules", "skills"]
        .iter()
        .all(|area| is_real_directory(&base.join(area)))
  })
}

fn movable_entries(path: &Path) -> Result<Vec<std::fs::DirEntry>> {
  let mut entries = Vec::new();
  for entry in read_dir(path).map_err(|error| Error::file("could not read vault directory", path, error))? {
    let entry = entry.map_err(|error| Error::file("could not read vault directory entry", path, error))?;
    let name = entry.file_name();
    if name == ".git" || is_backup_entry_name(&name) {
      continue;
    }
    entries.push(entry);
  }
  entries.sort_by_key(std::fs::DirEntry::file_name);
  Ok(entries)
}

fn inventory_entry(path: &Path, _top_level: bool, counts: &mut AdoptionCounts) -> Result<()> {
  let metadata = symlink_metadata(path).map_err(|error| Error::file("could not inspect existing file", path, error))?;
  let file_type = metadata.file_type();
  if path.file_name() == Some(std::ffi::OsStr::new("config.toml")) {
    return Err(Error::InvalidVaultSetup(format!(
      "{} looks like a {} config file inside the repository; move config files outside the adopted repository before adoption",
      path.display(),
      configuration::APP_NAME
    )));
  }
  if file_type.is_symlink() {
    counts.symlinks += 1;
    return Ok(());
  }
  if file_type.is_dir() {
    counts.directories += 1;
    return Ok(());
  }
  if file_type.is_file() {
    if is_hardlinked(&metadata) {
      return Err(Error::InvalidVaultSetup(format!(
        "{} has multiple hard links; adoption supports only files with a single link",
        path.display()
      )));
    }
    counts.files += 1;
    counts.bytes += metadata.len();
    return Ok(());
  }
  Err(Error::InvalidVaultSetup(format!(
    "{} is not a regular file, directory, or symlink; adoption supports only those three types",
    path.display()
  )))
}

fn snapshot_top_level(top_level: &[DirEntry], vault: &Path) -> Result<Vec<EntryFingerprint>> {
  let mut snapshot = Vec::new();
  for entry in top_level {
    snapshot_entry_into(&entry.path(), vault, &mut snapshot)?;
  }
  Ok(snapshot)
}

fn snapshot_entry_into(path: &Path, _vault: &Path, snapshot: &mut Vec<EntryFingerprint>) -> Result<()> {
  let metadata = symlink_metadata(path)
    .map_err(|error| Error::file("could not inspect existing file during adoption snapshot", path, error))?;
  let file_type = metadata.file_type();
  let relative = path.file_name().map_or_else(PathBuf::new, PathBuf::from);
  let (device, inode, modified_seconds, modified_nanos) = unix_identity(&metadata);
  snapshot.push(EntryFingerprint {
    relative,
    kind: match (file_type.is_symlink(), file_type.is_dir(), file_type.is_file()) {
      (true, _, _) => 3,
      (_, true, _) => 2,
      (_, _, true) => 1,
      _ => 0,
    },
    device,
    inode,
    mode: permission_mode(&metadata),
    length: metadata.len(),
    modified_seconds,
    modified_nanos,
    link_target: if file_type.is_symlink() {
      std::fs::read_link(path).ok()
    } else {
      None
    },
  });
  Ok(())
}

/// Fingerprints one tree by walking opened directory handles.
///
/// Every level is opened with `openat` relative to its parent handle using `O_NOFOLLOW`, and
/// directory listings come from the child handle, so a directory swapped for a symlink cannot
/// redirect the walk outside the tree being fingerprinted. Relative paths in the result are
/// rooted at `relative`, letting a tree fingerprinted before and after a quarantine rename be
/// compared directly.
fn fingerprint_tree_at(
  parent: &File,
  name: &std::ffi::OsStr,
  relative: &Path,
  out: &mut Vec<EntryFingerprint>,
) -> Result<()> {
  let view = directory_handle_path(parent, Path::new(""));
  let entry_path = view.join(name);
  let metadata = symlink_metadata(&entry_path)
    .map_err(|error| Error::file("could not inspect entry during adoption fingerprint", relative, error))?;
  let file_type = metadata.file_type();
  let (device, inode, modified_seconds, modified_nanos) = unix_identity(&metadata);
  out.push(EntryFingerprint {
    relative: relative.to_path_buf(),
    kind: match (file_type.is_symlink(), file_type.is_dir(), file_type.is_file()) {
      (true, _, _) => 3,
      (_, true, _) => 2,
      (_, _, true) => 1,
      _ => 0,
    },
    device,
    inode,
    mode: permission_mode(&metadata),
    length: metadata.len(),
    modified_seconds,
    modified_nanos,
    link_target: if file_type.is_symlink() {
      std::fs::read_link(&entry_path).ok()
    } else {
      None
    },
  });
  if file_type.is_dir() {
    let directory = File::from(
      openat(
        parent,
        name,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
      )
      .map_err(|error| {
        Error::file(
          "could not open directory during adoption fingerprint",
          relative,
          error.into(),
        )
      })?,
    );
    let mut children = Vec::new();
    for child in read_dir(directory_handle_path(&directory, Path::new("")))
      .map_err(|error| Error::file("could not list directory during adoption fingerprint", relative, error))?
    {
      let child =
        child.map_err(|error| Error::file("could not list directory during adoption fingerprint", relative, error))?;
      children.push(child.file_name());
    }
    children.sort();
    for child_name in children {
      fingerprint_tree_at(&directory, &child_name, &relative.join(&child_name), out)?;
    }
  }
  Ok(())
}

fn unix_identity(metadata: &std::fs::Metadata) -> (u64, u64, i64, i64) {
  #[cfg(unix)]
  {
    (metadata.dev(), metadata.ino(), metadata.mtime(), metadata.mtime_nsec())
  }
  #[cfg(not(unix))]
  {
    let _ = metadata;
    (0, 0, 0, 0)
  }
}

/// Digests the root entries shown in the adoption preview without opening their contents.
///
/// Directory entries are moved atomically as whole trees, so nested files and links are never
/// traversed during preview or adoption. The digest binds the displayed top-level selection;
/// changes inside a selected directory remain intact in the backup.
pub(super) fn adoption_content_digest(top_level: &[DirEntry], vault: &Path) -> Result<[u8; 32]> {
  let snapshot = snapshot_top_level(top_level, vault)?;
  let mut hasher = Sha256::new();
  for (entry, source) in snapshot.iter().zip(top_level) {
    hasher.update(entry.relative.as_os_str().as_encoded_bytes());
    hasher.update([entry.kind]);
    hasher.update(entry.device.to_be_bytes());
    hasher.update(entry.inode.to_be_bytes());
    hasher.update(entry.mode.to_be_bytes());
    hasher.update(entry.length.to_be_bytes());
    hasher.update(entry.modified_seconds.to_be_bytes());
    hasher.update(entry.modified_nanos.to_be_bytes());
    if let Some(target) = &entry.link_target {
      hasher.update(target.as_os_str().as_encoded_bytes());
    }
    if entry.kind == 1 {
      hasher.update(root_file_digest(&source.path())?);
    }
    hasher.update([0]);
  }
  let digest = hasher.finalize();
  let mut output = [0_u8; 32];
  output.copy_from_slice(&digest);
  Ok(output)
}

#[cfg(test)]
fn ensure_unchanged(current: &[EntryFingerprint], expected: &[EntryFingerprint], vault: &Path) -> Result<()> {
  if current == expected {
    return Ok(());
  }
  Err(Error::InvalidVaultSetup(format!(
    "the repository at {} changed during adoption; originals were left unchanged",
    vault.display()
  )))
}

fn is_hardlinked(metadata: &std::fs::Metadata) -> bool {
  #[cfg(unix)]
  {
    metadata.nlink() > 1
  }
  #[cfg(not(unix))]
  {
    let _ = metadata;
    false
  }
}

fn permission_mode(metadata: &std::fs::Metadata) -> u32 {
  #[cfg(unix)]
  {
    metadata.mode() & 0o7777
  }
  #[cfg(not(unix))]
  {
    let _ = metadata;
    0o644
  }
}

fn root_file_digest(path: &Path) -> Result<[u8; 32]> {
  let mut options = OpenOptions::new();
  options
    .read(true)
    .custom_flags((OFlags::NOFOLLOW | OFlags::NONBLOCK).bits().cast_signed());
  let mut file = options
    .open(path)
    .map_err(|error| Error::file("could not read root file during adoption preview", path, error))?;
  if !file
    .metadata()
    .map_err(|error| Error::file("could not inspect root file during adoption preview", path, error))?
    .is_file()
  {
    return Err(Error::InvalidVaultSetup(format!(
      "{} changed type during adoption preview",
      path.display()
    )));
  }
  let mut hasher = Sha256::new();
  let mut buffer = [0_u8; 8192];
  loop {
    let read = file
      .read(&mut buffer)
      .map_err(|error| Error::file("could not read root file during adoption preview", path, error))?;
    if read == 0 {
      break;
    }
    hasher.update(&buffer[..read]);
  }
  let digest = hasher.finalize();
  let mut output = [0_u8; 32];
  output.copy_from_slice(&digest);
  Ok(output)
}

fn validate_scaffold(path: &Path) -> Result<()> {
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
    match symlink_metadata(&folder) {
      Ok(metadata) if metadata.is_dir() && !metadata.file_type().is_symlink() => {}
      _ => {
        return Err(Error::InvalidVaultSetup(format!(
          "vault scaffold is incomplete: {} is missing or is not a directory",
          folder.display()
        )));
      }
    }
  }
  Ok(())
}

fn open_directory_nofollow(path: &Path) -> Result<File> {
  let mut options = OpenOptions::new();
  options.read(true).custom_flags(
    (OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC)
      .bits()
      .cast_signed(),
  );
  options
    .open(path)
    .map_err(|error| Error::file("could not securely open repository directory", path, error))
}

fn directory_handle_path(directory: &File, fallback: &Path) -> PathBuf {
  #[cfg(target_os = "linux")]
  {
    let _ = fallback;
    PathBuf::from(format!("/proc/self/fd/{}", directory.as_raw_fd()))
  }
  #[cfg(not(target_os = "linux"))]
  {
    let _ = directory;
    fallback.to_path_buf()
  }
}

fn is_backup_entry_name(name: &std::ffi::OsStr) -> bool {
  if name == BACKUP_DIRECTORY {
    return true;
  }
  let legacy_prefix = format!("{}-", configuration::LEGACY_BACKUP_DIR_NAME);
  let current_prefix = format!("{BACKUP_DIRECTORY}-");
  name
    .to_str()
    .and_then(|name| {
      name
        .strip_prefix(current_prefix.as_str())
        .or_else(|| name.strip_prefix(legacy_prefix.as_str()))
    })
    .is_some_and(|suffix| !suffix.is_empty() && suffix.bytes().all(|byte| byte.is_ascii_digit()))
}

fn next_backup_path(path: &Path) -> PathBuf {
  let mut candidate = path.join(BACKUP_DIRECTORY);
  let mut suffix = 1;
  while symlink_metadata(&candidate).is_ok() {
    candidate = path.join(format!("{BACKUP_DIRECTORY}-{suffix}"));
    suffix += 1;
  }
  candidate
}

/// Outcome of one `git push` attempt.
pub(super) enum VaultPushOutcome {
  Pushed,
  NoOrigin,
  Conflict(String),
  Failed(String),
}

/// Runs Git in `path` and returns its captured output without judging the status.
fn git_output(path: &Path, arguments: &[std::ffi::OsString]) -> Result<std::process::Output> {
  Command::new("git")
    .env("GIT_TERMINAL_PROMPT", "0")
    .args(arguments)
    .current_dir(path)
    .output()
    .map_err(|error| Error::CommandSpawn {
      command: "git",
      path: path.to_path_buf(),
      source: error,
    })
}

fn command_failed(path: &Path, output: &std::process::Output) -> Error {
  Error::CommandFailed {
    command: "git",
    path: path.to_path_buf(),
    status: output.status,
    output: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
  }
}

fn git_text(path: &Path, arguments: &[&str]) -> Result<Option<String>> {
  let args: Vec<std::ffi::OsString> = arguments.iter().map(std::ffi::OsString::from).collect();
  let output = git_output(path, &args)?;
  if output.status.success() {
    Ok(Some(String::from_utf8_lossy(&output.stdout).trim().to_owned()))
  } else {
    Ok(None)
  }
}

/// Whether `path` sits inside a Git work tree.
pub(super) fn is_git_work_tree(path: &Path) -> Result<bool> {
  Ok(git_text(path, &["rev-parse", "--is-inside-work-tree"])?.as_deref() == Some("true"))
}

/// The configured `origin` URL, when the repository has one.
pub(super) fn origin_url(path: &Path) -> Option<String> {
  git_text(path, &["remote", "get-url", "origin"]).ok().flatten()
}

/// Visibility trees sync commits are scoped to. Anything else in the
/// checkout (tooling, backups from adoption, runtime state) is left alone.
pub(super) fn vault_visibility_paths(path: &Path) -> Vec<PathBuf> {
  VISIBILITY_DIRECTORIES
    .iter()
    .filter(|directory| path.join(directory).is_dir())
    .map(PathBuf::from)
    .collect()
}

/// Runs `git status --porcelain=v1 -z` over `paths`; records stay NUL-split.
fn vault_status_records(path: &Path, paths: &[PathBuf]) -> Result<Vec<Vec<u8>>> {
  let mut args: Vec<std::ffi::OsString> = ["status", "--porcelain=v1", "-z", "--untracked-files=all", "--"]
    .iter()
    .map(std::ffi::OsString::from)
    .collect();
  args.extend(paths.iter().map(|path| path.as_os_str().to_owned()));
  let output = git_output(path, &args)?;
  if !output.status.success() {
    return Err(command_failed(path, &output));
  }
  Ok(
    output
      .stdout
      .split(|byte| *byte == 0)
      .filter(|record| !record.is_empty())
      .map(<[u8]>::to_vec)
      .collect(),
  )
}

/// Whether any record is an unmerged (conflicted) path.
pub(super) fn has_unmerged_changes(path: &Path, paths: &[PathBuf]) -> Result<bool> {
  if paths.is_empty() {
    return Ok(false);
  }
  for record in vault_status_records(path, paths)? {
    if record.len() >= 2
      && matches!(
        (record[0], record[1]),
        (b'U', _) | (_, b'U') | (b'A', b'A') | (b'D', b'D')
      )
    {
      return Ok(true);
    }
  }
  Ok(false)
}

/// Whether every changed vault path has been untouched for a couple of
/// seconds, so a sync pass never snapshots a half-written note.
pub(super) fn vault_changes_have_settled(path: &Path, paths: &[PathBuf]) -> Result<bool> {
  if paths.is_empty() {
    return Ok(true);
  }
  let now = std::time::SystemTime::now();
  let mut rename_source_next = false;
  for record in vault_status_records(path, paths)? {
    let relative: PathBuf = if rename_source_next {
      rename_source_next = false;
      PathBuf::from(String::from_utf8_lossy(&record).into_owned())
    } else {
      if record.len() < 4 {
        continue;
      }
      if record[0] == b'R' || record[0] == b'C' || record[1] == b'R' || record[1] == b'C' {
        rename_source_next = true;
      }
      PathBuf::from(String::from_utf8_lossy(&record[3..]).into_owned())
    };
    let recently_touched = symlink_metadata(path.join(&relative))
      .and_then(|metadata| metadata.modified())
      .is_ok_and(|modified| {
        now
          .duration_since(modified)
          .is_ok_and(|age| age < std::time::Duration::from_secs(2))
      });
    if recently_touched {
      return Ok(false);
    }
  }
  Ok(true)
}

/// Stages the vault visibility trees and commits them when anything changed.
/// Returns whether a commit was created.
pub(super) fn commit_vault_changes(path: &Path, paths: &[PathBuf]) -> Result<bool> {
  if paths.is_empty() {
    return Ok(false);
  }
  let mut add_args: Vec<std::ffi::OsString> = ["add", "--all", "--"].iter().map(std::ffi::OsString::from).collect();
  add_args.extend(paths.iter().map(|entry| entry.as_os_str().to_owned()));
  let output = git_output(path, &add_args)?;
  if !output.status.success() {
    return Err(command_failed(path, &output));
  }
  let mut diff_args: Vec<std::ffi::OsString> = ["diff", "--cached", "--quiet", "--"]
    .iter()
    .map(std::ffi::OsString::from)
    .collect();
  diff_args.extend(paths.iter().map(|entry| entry.as_os_str().to_owned()));
  let diff = git_output(path, &diff_args)?;
  if diff.status.success() {
    return Ok(false);
  }
  if diff.status.code() != Some(1) {
    return Err(command_failed(path, &diff));
  }
  // Mirror the initial-commit identity when the user has not configured one.
  let mut commit_args: Vec<std::ffi::OsString> = Vec::new();
  if git_text(path, &["config", "--get", "user.name"])?.is_none() {
    commit_args.push("-c".into());
    commit_args.push(format!("user.name={}", configuration::APP_NAME).into());
  }
  if git_text(path, &["config", "--get", "user.email"])?.is_none() {
    commit_args.push("-c".into());
    commit_args.push(format!("user.email={}@localhost", configuration::APP_SLUG).into());
  }
  commit_args.extend(
    ["commit", "--quiet", "-m", "Sync vault changes", "--only", "--"]
      .iter()
      .map(std::ffi::OsString::from),
  );
  commit_args.extend(paths.iter().map(|entry| entry.as_os_str().to_owned()));
  let output = git_output(path, &commit_args)?;
  if !output.status.success() {
    return Err(command_failed(path, &output));
  }
  Ok(true)
}

fn push_failure_detail(output: &std::process::Output) -> String {
  let text = format!(
    "{}{}",
    String::from_utf8_lossy(&output.stderr),
    String::from_utf8_lossy(&output.stdout)
  );
  let lines: Vec<&str> = text.lines().filter(|line| !line.trim().is_empty()).collect();
  let start = lines.len().saturating_sub(3);
  let detail = lines[start..].join(" ");
  detail.trim().to_owned()
}

/// Pushes the current branch to `origin`, setting its upstream on first push.
pub(super) fn push_current_branch(path: &Path) -> Result<VaultPushOutcome> {
  if origin_url(path).is_none() {
    return Ok(VaultPushOutcome::NoOrigin);
  }
  let Some(branch) = git_text(path, &["branch", "--show-current"])? else {
    return Ok(VaultPushOutcome::Failed(
      "detached HEAD; switch to a branch before syncing".into(),
    ));
  };
  if branch.is_empty() {
    return Ok(VaultPushOutcome::Failed(
      "detached HEAD; switch to a branch before syncing".into(),
    ));
  }
  let has_upstream = git_text(path, &["rev-parse", "--abbrev-ref", "--symbolic-full-name", "@{u}"])?.is_some();
  let args: Vec<std::ffi::OsString> = if has_upstream {
    ["push", "--quiet"].iter().map(std::ffi::OsString::from).collect()
  } else {
    ["push", "--quiet", "--set-upstream", "origin", branch.as_str()]
      .iter()
      .map(std::ffi::OsString::from)
      .collect()
  };
  let output = git_output(path, &args)?;
  if output.status.success() {
    return Ok(VaultPushOutcome::Pushed);
  }
  let detail = push_failure_detail(&output);
  let full = format!(
    "{}{}",
    String::from_utf8_lossy(&output.stderr),
    String::from_utf8_lossy(&output.stdout)
  )
  .to_lowercase();
  if full.contains("non-fast-forward")
    || full.contains("fetch first")
    || full.contains("[rejected]")
    || full.contains("updates were rejected")
  {
    Ok(VaultPushOutcome::Conflict(detail))
  } else {
    Ok(VaultPushOutcome::Failed(detail))
  }
}

pub(super) fn run_git(path: &Path, arguments: &[&str]) -> Result<()> {
  let output = Command::new("git")
    .env("GIT_TERMINAL_PROMPT", "0")
    .args(arguments)
    .current_dir(path)
    .output()
    .map_err(|error| Error::CommandSpawn {
      command: "git",
      path: path.to_path_buf(),
      source: error,
    })?;
  if output.status.success() {
    return Ok(());
  }
  Err(Error::CommandFailed {
    command: "git",
    path: path.to_path_buf(),
    status: output.status,
    output: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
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
      for area in ["memory", "rules"] {
        assert!(committed.contains(&format!("{visibility}/{area}/.gitkeep")));
      }
      assert!(!committed.contains(&format!("{visibility}/skills/.gitkeep")));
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

  #[test]
  fn adoption_moves_existing_material_into_a_backup_folder() {
    let directory = TestDirectory::new();
    let vault = existing_repository(&directory.0);
    let head_before = String::from_utf8_lossy(&git_output(&vault, &["rev-parse", "HEAD"]).stdout).into_owned();

    let backup = adopt_with_preview(&vault)
      .expect("existing repository should be adopted")
      .expect("existing material should be backed up");

    assert_eq!(backup, vault.join(configuration::BACKUP_DIR_NAME));
    assert_eq!(read_to_string(backup.join("notes.txt")).unwrap(), "tracked notes\n");
    assert_eq!(read_to_string(backup.join("old/draft.md")).unwrap(), "draft\n");
    assert!(!vault.join("notes.txt").exists());
    assert_eq!(read_to_string(backup.join("public/keep.md")).unwrap(), "kept\n");
    assert!(!vault.join("public/keep.md").exists());
    assert!(vault.join("public/.gitkeep").exists());
    assert!(vault.join("private/rules/.gitkeep").exists());
    assert_eq!(
      String::from_utf8_lossy(&git_output(&vault, &["rev-parse", "HEAD"]).stdout),
      head_before
    );
    let status = String::from_utf8_lossy(&git_output(&vault, &["status", "--porcelain"]).stdout).into_owned();
    assert!(status.contains("D notes.txt"), "{status}");
    assert!(
      status.contains(&format!("?? {}/", configuration::BACKUP_DIR_NAME)),
      "{status}"
    );
    assert!(status.contains("?? public/.gitkeep"), "{status}");
    for entry in read_dir(&backup).expect("backup should be listed") {
      let entry = entry.expect("backup entry should be readable");
      assert!(
        !entry.file_name().to_string_lossy().starts_with(".quarantine-"),
        "quarantine name should be finalized: {}",
        entry.file_name().to_string_lossy()
      );
    }
  }

  #[test]
  fn adoption_uses_the_next_backup_name_when_one_exists() {
    let directory = TestDirectory::new();
    let vault = existing_repository(&directory.0);
    create_dir_all(vault.join(configuration::BACKUP_DIR_NAME)).expect("first backup should be created");
    write(
      vault.join(format!("{}/previous.txt", configuration::BACKUP_DIR_NAME)),
      "previous\n",
    )
    .expect("previous backup should be written");

    let backup = adopt_with_preview(&vault)
      .expect("existing repository should be adopted")
      .expect("existing material should be backed up");

    assert_eq!(backup, vault.join(format!("{}-1", configuration::BACKUP_DIR_NAME)));
    assert_eq!(
      read_to_string(vault.join(format!("{}/previous.txt", configuration::BACKUP_DIR_NAME))).unwrap(),
      "previous\n"
    );
    assert_eq!(read_to_string(backup.join("notes.txt")).unwrap(), "tracked notes\n");
  }

  #[test]
  fn adoption_refuses_staged_changes_without_moving_anything() {
    let directory = TestDirectory::new();
    let vault = directory.0.join("existing-repository");
    create_dir_all(&vault).expect("repository directory should be created");
    git_output(&vault, &["init", "--quiet"]);
    write(vault.join("notes.txt"), "staged\n").expect("note should be written");
    git_output(&vault, &["add", "--", "notes.txt"]);

    assert!(adopt_with_preview(&vault).is_err());

    assert_eq!(read_to_string(vault.join("notes.txt")).unwrap(), "staged\n");
    assert!(!vault.join(configuration::BACKUP_DIR_NAME).exists());
    assert!(!vault.join("public/.gitkeep").exists());
  }

  #[test]
  fn adoption_refuses_a_folder_that_is_not_a_repository() {
    let directory = TestDirectory::new();
    let vault = directory.0.join("plain-folder");
    create_dir_all(&vault).expect("folder should be created");
    write(vault.join("keep.txt"), "keep\n").expect("existing file should be written");

    assert!(adopt_with_preview(&vault).is_err());

    assert_eq!(read_to_string(vault.join("keep.txt")).unwrap(), "keep\n");
    assert!(!vault.join(".git").exists());
    assert!(!vault.join(configuration::BACKUP_DIR_NAME).exists());
    assert!(!vault.join("public/.gitkeep").exists());
  }

  #[test]
  fn adoption_refuses_a_subdirectory_of_a_repository() {
    let directory = TestDirectory::new();
    let vault = existing_repository(&directory.0);
    let subfolder = vault.join("old");

    assert!(adopt_with_preview(&subfolder).is_err());

    assert_eq!(read_to_string(subfolder.join("draft.md")).unwrap(), "draft\n");
    assert!(!vault.join(configuration::BACKUP_DIR_NAME).exists());
  }

  #[test]
  fn adoption_requires_confirmation_before_changing_the_repository() {
    let directory = TestDirectory::new();
    let vault = existing_repository(&directory.0);

    let result = super::super::setup_vault_blocking_with_override(
      &directory.0,
      VaultSetupRequest {
        name: "adopted".into(),
        path: vault.clone(),
        source: VaultSetupSource::ExistingRepository {
          confirmed: false,
          expected_digest: None,
        },
      },
      None,
    );

    assert!(result.is_err());
    assert_eq!(read_to_string(vault.join("notes.txt")).unwrap(), "tracked notes\n");
    assert!(!vault.join(configuration::BACKUP_DIR_NAME).exists());
    assert!(!vault.join("public/.gitkeep").exists());
  }

  #[test]
  fn confirmed_adoption_reports_the_backup_folder() {
    let directory = TestDirectory::new();
    let vault = existing_repository(&directory.0);

    let outcome = super::super::setup_vault_blocking_with_override(
      &directory.0,
      VaultSetupRequest {
        name: "adopted".into(),
        path: vault.clone(),
        source: VaultSetupSource::ExistingRepository {
          confirmed: true,
          expected_digest: Some({
            let inventory = adoption_inventory(&vault).expect("repository should be inventoried");
            adoption_content_digest(&inventory.top_level, &vault).expect("digest should be computed")
          }),
        },
      },
      None,
    )
    .expect("confirmed adoption should succeed");

    assert_eq!(outcome.path, vault);
    assert_eq!(outcome.backup_path, Some(vault.join(configuration::BACKUP_DIR_NAME)));
    assert_eq!(outcome.remote_url, None);
  }

  #[test]
  fn adoption_preview_counts_supported_entries_and_changes_nothing() {
    let directory = TestDirectory::new();
    let vault = existing_repository(&directory.0);

    let preview =
      super::super::preview_vault_adoption(&directory.0, &vault).expect("existing repository should be previewable");

    assert_eq!(preview.path, vault);
    assert_eq!(preview.backup_path, Some(vault.join(configuration::BACKUP_DIR_NAME)));
    assert_eq!(preview.top_level_entries, ["notes.txt", "old", "public"]);
    assert_eq!(preview.files, 1);
    assert_eq!(preview.directories, 2);
    assert_eq!(preview.symlinks, 0);
    assert_eq!(preview.bytes, "tracked notes\n".len() as u64);
    assert!(!vault.join(configuration::BACKUP_DIR_NAME).exists());
    assert!(!vault.join("public/.gitkeep").exists());
    assert_eq!(read_to_string(vault.join("notes.txt")).unwrap(), "tracked notes\n");
  }

  #[test]
  fn adoption_preserves_modes_and_symlinks_in_the_verified_backup() {
    let directory = TestDirectory::new();
    let vault = existing_repository(&directory.0);
    write(vault.join("script.sh"), "#!/bin/sh\n").expect("script should be written");
    set_permissions(vault.join("script.sh"), Permissions::from_mode(0o751)).expect("script mode should be set");
    set_permissions(vault.join("notes.txt"), Permissions::from_mode(0o640)).expect("note mode should be set");
    std::os::unix::fs::symlink("notes.txt", vault.join("link-to-notes")).expect("top-level symlink should be created");
    std::os::unix::fs::symlink("../notes.txt", vault.join("old/draft-link")).expect("nested symlink should be created");

    let backup = adopt_with_preview(&vault)
      .expect("existing repository should be adopted")
      .expect("existing material should be backed up");

    assert_eq!(mode_of(&backup.join("script.sh")), 0o751);
    assert_eq!(mode_of(&backup.join("notes.txt")), 0o640);
    assert_eq!(
      std::fs::read_link(backup.join("link-to-notes")).unwrap(),
      Path::new("notes.txt")
    );
    assert_eq!(
      std::fs::read_link(backup.join("old/draft-link")).unwrap(),
      Path::new("../notes.txt")
    );
    assert!(!vault.join("link-to-notes").exists());
    assert!(!vault.join("script.sh").exists());
  }

  #[test]
  fn adoption_refuses_a_fifo_without_changing_anything() {
    let directory = TestDirectory::new();
    let vault = existing_repository(&directory.0);
    Command::new("mkfifo")
      .arg(vault.join("pipe"))
      .status()
      .expect("mkfifo should run");

    let error = adopt_with_preview(&vault).expect_err("a FIFO should fail closed");

    assert!(error.to_string().contains("only those three types"), "{error}");
    assert!(super::super::preview_vault_adoption(&directory.0, &vault).is_err());
    assert!(symlink_metadata(vault.join("pipe")).unwrap().file_type().is_fifo());
    assert_eq!(read_to_string(vault.join("notes.txt")).unwrap(), "tracked notes\n");
    assert!(!vault.join(configuration::BACKUP_DIR_NAME).exists());
    assert!(!vault.join("public/.gitkeep").exists());
  }

  #[test]
  fn adoption_refuses_hardlinked_files_without_changing_anything() {
    let directory = TestDirectory::new();
    let vault = existing_repository(&directory.0);
    std::fs::hard_link(vault.join("notes.txt"), vault.join("notes-copy.txt")).expect("hard link should be created");

    let error = adopt_with_preview(&vault).expect_err("hardlinked files should fail closed");

    assert!(error.to_string().contains("multiple hard links"), "{error}");
    assert_eq!(read_to_string(vault.join("notes.txt")).unwrap(), "tracked notes\n");
    assert_eq!(read_to_string(vault.join("notes-copy.txt")).unwrap(), "tracked notes\n");
    assert!(!vault.join(configuration::BACKUP_DIR_NAME).exists());
    assert!(!vault.join("public/.gitkeep").exists());
  }

  #[test]
  fn adoption_rename_preserves_restricted_file_metadata_and_contents() {
    let directory = TestDirectory::new();
    let vault = existing_repository(&directory.0);
    write(vault.join("secret.txt"), "secret\n").expect("secret should be written");
    set_permissions(vault.join("secret.txt"), Permissions::from_mode(0o400)).expect("secret mode should be set");
    let original_metadata = std::fs::metadata(vault.join("secret.txt")).expect("metadata should be readable");

    let outcome = adopt_with_preview(&vault).expect("rename should not require reading the file");

    let backup = outcome.expect("existing files should be backed up");
    let backed_up = backup.join("secret.txt");
    assert_eq!(std::fs::read_to_string(&backed_up).unwrap(), "secret\n");
    let backed_up_metadata = std::fs::metadata(&backed_up).expect("backup metadata should be readable");
    assert_eq!(backed_up_metadata.mode() & 0o7777, 0o400);
    assert_eq!(backed_up_metadata.uid(), original_metadata.uid());
    assert_eq!(backed_up_metadata.gid(), original_metadata.gid());
    assert_eq!(backed_up_metadata.mtime(), original_metadata.mtime());
    assert!(!vault.join("secret.txt").exists());
    assert!(vault.join("public/.gitkeep").exists());
  }

  #[test]
  fn adoption_refuses_a_repository_that_already_has_the_complete_vault_layout() {
    let directory = TestDirectory::new();
    let vault = directory.0.join("existing-vault");
    for visibility in ["public", "internal", "private"] {
      for area in ["", "memory", "rules", "skills"] {
        create_dir_all(vault.join(visibility).join(area)).expect("vault directory should be created");
      }
    }
    git_output(&vault, &["init", "--quiet"]);
    write(vault.join("private/memory/preference.md"), "preference\n").expect("preference should be written");

    let error = adopt_with_preview(&vault).expect_err("a complete vault layout should be refused");

    assert!(error.to_string().contains("already contains a complete"), "{error}");
    assert!(error.to_string().contains("open the existing vault"), "{error}");
    assert!(super::super::preview_vault_adoption(&directory.0, &vault).is_err());
    assert_eq!(
      read_to_string(vault.join("private/memory/preference.md")).unwrap(),
      "preference\n"
    );
    assert!(!vault.join(configuration::BACKUP_DIR_NAME).exists());
    assert!(!vault.join("public/.gitkeep").exists());
  }

  #[test]
  fn adoption_includes_hidden_runtime_and_lock_entries() {
    let directory = TestDirectory::new();
    let vault = existing_repository(&directory.0);
    create_dir_all(vault.join(".runtime")).expect("runtime directory should be created");
    write(vault.join(".runtime/state.json"), "runtime\n").expect("runtime state should be written");
    write(vault.join(".hidden-file"), "hidden\n").expect("hidden file should be written");
    write(vault.join("app.lock"), "lock\n").expect("lock file should be written");

    let preview =
      super::super::preview_vault_adoption(&directory.0, &vault).expect("existing repository should be previewable");
    assert!(
      preview.top_level_entries.contains(&".hidden-file".to_owned()),
      "{:?}",
      preview.top_level_entries
    );
    assert!(
      preview.top_level_entries.contains(&".runtime".to_owned()),
      "{:?}",
      preview.top_level_entries
    );
    assert!(
      preview.top_level_entries.contains(&"app.lock".to_owned()),
      "{:?}",
      preview.top_level_entries
    );
    assert!(!preview.top_level_entries.contains(&".git".to_owned()));
    assert_eq!(preview.files, 3);
    assert_eq!(preview.directories, 3);

    let backup = adopt_with_preview(&vault)
      .expect("existing repository should be adopted")
      .expect("existing material should be backed up");

    assert_eq!(read_to_string(backup.join(".runtime/state.json")).unwrap(), "runtime\n");
    assert_eq!(read_to_string(backup.join(".hidden-file")).unwrap(), "hidden\n");
    assert_eq!(read_to_string(backup.join("app.lock")).unwrap(), "lock\n");
    assert!(!vault.join(".runtime").exists());
    assert!(!vault.join("app.lock").exists());
    assert!(vault.join(".git").exists());
  }

  #[test]
  fn adoption_snapshot_detects_edits_and_symlink_replacement() {
    let directory = TestDirectory::new();
    let vault = existing_repository(&directory.0);
    let inventory = adoption_inventory(&vault).expect("repository should be inventoried");
    let original = snapshot_top_level(&inventory.top_level, &vault).expect("snapshot should be taken");

    write(vault.join("notes.txt"), "tracked notes\nchanged\n").expect("note should be edited");
    let edited = snapshot_top_level(&inventory.top_level, &vault).expect("snapshot should be taken");
    assert!(ensure_unchanged(&edited, &original, &vault).is_err());

    write(vault.join("notes.txt"), "tracked notes\n").expect("note should be restored");
    remove_file(vault.join("notes.txt")).expect("note should be removed");
    std::os::unix::fs::symlink("old/draft.md", vault.join("notes.txt")).expect("symlink should be created");
    let replaced = snapshot_top_level(&inventory.top_level, &vault).expect("snapshot should be taken");
    assert!(ensure_unchanged(&replaced, &original, &vault).is_err());
  }

  #[test]
  fn adoption_refuses_a_config_file_inside_the_repository() {
    let directory = TestDirectory::new();
    let vault = existing_repository(&directory.0);
    write(vault.join("config.toml"), "default = 'adopted'\n").expect("config should be written");

    let error = adopt_with_preview(&vault).expect_err("a config file in the tree should fail closed");

    assert!(
      error.to_string().contains("config file inside the repository"),
      "{error}"
    );
    assert!(super::super::preview_vault_adoption(&directory.0, &vault).is_err());
    assert_eq!(
      read_to_string(vault.join("config.toml")).unwrap(),
      "default = 'adopted'\n"
    );
    assert_eq!(read_to_string(vault.join("notes.txt")).unwrap(), "tracked notes\n");
    assert!(!vault.join(configuration::BACKUP_DIR_NAME).exists());
    assert!(!vault.join("public/.gitkeep").exists());
  }

  #[test]
  fn adoption_resolves_config_paths_through_symlinked_parents() {
    let directory = TestDirectory::new();
    let vault = existing_repository(&directory.0);
    let alias = directory.0.join("repo-alias");
    std::os::unix::fs::symlink(&vault, &alias).expect("repository alias should be created");
    let config = alias.join("settings.toml");

    let error = super::super::validate_vault_config_outside(&vault, Some(&config))
      .expect_err("config path through a symlinked parent must be refused");

    assert!(error.to_string().contains("inside the repository"), "{error}");
  }

  #[test]
  fn adoption_keeps_the_backup_private_and_preserves_nested_entries() {
    let directory = TestDirectory::new();
    let vault = existing_repository(&directory.0);
    create_dir_all(vault.join("locked")).expect("locked directory should be created");
    write(vault.join("locked/secret.txt"), "secret\n").expect("secret should be written");
    set_permissions(vault.join("locked/secret.txt"), Permissions::from_mode(0o000)).expect("secret mode should be set");

    let backup = adopt_with_preview(&vault)
      .expect("whole-directory rename should not need to read children")
      .expect("existing material should be backed up");
    assert_eq!(mode_of(&vault.join(configuration::BACKUP_DIR_NAME)), 0o700);
    assert_eq!(mode_of(&backup.join("locked/secret.txt")), 0o000);
    set_permissions(backup.join("locked/secret.txt"), Permissions::from_mode(0o600))
      .expect("test should restore access to the backed-up file");
    assert_eq!(read_to_string(backup.join("locked/secret.txt")).unwrap(), "secret\n");
    assert!(vault.join("public/.gitkeep").exists());
  }

  #[test]
  fn adoption_confirmation_digest_tracks_the_previewed_root_entries() {
    let directory = TestDirectory::new();
    let vault = existing_repository(&directory.0);
    let inventory = adoption_inventory(&vault).expect("repository should be inventoried");
    let before = adoption_content_digest(&inventory.top_level, &vault).expect("digest should be computed");
    let again = adoption_content_digest(&inventory.top_level, &vault).expect("digest should be computed");
    assert_eq!(before, again);

    // A root file rewrite changes its metadata fingerprint, even when its length is unchanged.
    write(vault.join("notes.txt"), "tracked n0tes\n").expect("note should be rewritten");
    let after = adoption_content_digest(&inventory.top_level, &vault).expect("digest should be computed");
    assert_ne!(before, after);
  }

  #[test]
  fn adoption_refuses_root_file_drift_between_confirm_and_move() {
    let directory = TestDirectory::new();
    let vault = existing_repository(&directory.0);
    let inventory = adoption_inventory(&vault).expect("repository should be inventoried");
    let confirmed_digest = adoption_content_digest(&inventory.top_level, &vault).expect("digest should be computed");
    write(vault.join("notes.txt"), "changed notes\n").expect("note should be rewritten");

    let error = adopt_existing_repository(&vault, Some(confirmed_digest))
      .expect_err("core adoption should reject a root-file rewrite after confirmation");

    assert!(
      error.to_string().contains("changed after its adoption preview"),
      "{error}"
    );
    assert_eq!(read_to_string(vault.join("notes.txt")).unwrap(), "changed notes\n");
    assert!(!vault.join(configuration::BACKUP_DIR_NAME).exists());
  }

  fn backdate(path: &Path) {
    let file = OpenOptions::new()
      .write(true)
      .open(path)
      .expect("file should open for backdating");
    file
      .set_modified(std::time::SystemTime::now() - std::time::Duration::from_secs(60))
      .expect("file mtime should be backdated");
  }

  fn sync_test_remote(parent: &Path) -> (PathBuf, PathBuf) {
    let vault = parent.join("vault");
    initialize_local_repo(&vault).expect("vault should initialize");
    let bare = parent.join("remote.git");
    git_output(
      parent,
      &["init", "--quiet", "--bare", bare.to_str().expect("bare path")],
    );
    git_output(&vault, &["remote", "add", "origin", bare.to_str().expect("bare path")]);
    (vault, bare)
  }

  fn bare_head_files(bare: &Path, vault: &Path) -> String {
    let branch = String::from_utf8_lossy(&git_output(vault, &["branch", "--show-current"]).stdout)
      .trim()
      .to_owned();
    let shown = git_output(
      bare,
      &["show", "--format=", "--name-only", &format!("refs/heads/{branch}")],
    );
    String::from_utf8_lossy(&shown.stdout).into_owned()
  }

  #[test]
  fn sync_commits_and_pushes_only_vault_trees() {
    let directory = TestDirectory::new();
    let (vault, bare) = sync_test_remote(&directory.0);
    let note = vault.join("public/memory/note.md");
    write(&note, "# Note\n").expect("note should be written");
    write(vault.join("unrelated.txt"), "keep out\n").expect("unrelated file should be written");
    backdate(&note);

    let outcome = super::super::sync_vault_blocking(&vault).expect("sync should run");
    assert_eq!(outcome.phase, super::super::VaultSyncPhase::Synced);
    assert!(outcome.committed);
    assert!(outcome.pushed);
    let pushed = bare_head_files(&bare, &vault);
    assert!(pushed.contains("public/memory/note.md"), "{pushed}");
    assert!(!pushed.contains("unrelated.txt"), "{pushed}");
    let status = String::from_utf8_lossy(&git_output(&vault, &["status", "--porcelain"]).stdout).into_owned();
    assert!(status.contains("?? unrelated.txt"), "{status}");
  }

  #[test]
  fn sync_without_a_remote_commits_locally_only() {
    let directory = TestDirectory::new();
    let vault = directory.0.join("local-vault");
    initialize_local_repo(&vault).expect("vault should initialize");
    let note = vault.join("internal/memory/note.md");
    write(&note, "# Note\n").expect("note should be written");
    backdate(&note);

    let outcome = super::super::sync_vault_blocking(&vault).expect("sync should run");
    assert_eq!(outcome.phase, super::super::VaultSyncPhase::LocalOnly);
    assert!(outcome.committed);
    assert!(!outcome.pushed);
  }

  #[test]
  fn sync_stops_on_a_non_fast_forward_remote() {
    let directory = TestDirectory::new();
    let (vault, bare) = sync_test_remote(&directory.0);
    let note = vault.join("public/memory/note.md");
    write(&note, "# One\n").expect("note should be written");
    backdate(&note);
    let first = super::super::sync_vault_blocking(&vault).expect("first sync should run");
    assert_eq!(first.phase, super::super::VaultSyncPhase::Synced);

    let other = directory.0.join("other-clone");
    git_output(
      &directory.0,
      &[
        "clone",
        "--quiet",
        bare.to_str().expect("bare path"),
        other.to_str().expect("clone path"),
      ],
    );
    write(other.join("public/memory/note.md"), "# Two\n").expect("clone note should be written");
    git_output(
      &other,
      &[
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@localhost",
        "commit",
        "--quiet",
        "-a",
        "-m",
        "advance remote",
      ],
    );
    git_output(&other, &["push", "--quiet", "origin", "HEAD"]);

    write(&note, "# Three\n").expect("vault note should be rewritten");
    backdate(&note);
    let outcome = super::super::sync_vault_blocking(&vault).expect("second sync should run");
    assert_eq!(outcome.phase, super::super::VaultSyncPhase::Conflict);
    assert!(!outcome.pushed);
  }

  #[test]
  fn google_drive_setup_places_the_vault_in_the_synced_folder() {
    let directory = TestDirectory::new();
    let vault = directory.0.join("Google Drive/My Drive/notes");
    let outcome = super::super::setup_vault_blocking_with_override(
      &directory.0,
      VaultSetupRequest {
        name: "drive-notes".into(),
        path: vault.clone(),
        source: VaultSetupSource::GoogleDrive,
      },
      None,
    )
    .expect("Drive vault should be created");
    assert_eq!(outcome.path, vault);
    assert!(vault.join("public/.gitkeep").exists());
    assert_eq!(outcome.remote_url, None);

    let plain = directory.0.join("plain-notes");
    let refused = super::super::setup_vault_blocking_with_override(
      &directory.0,
      VaultSetupRequest {
        name: "plain-notes".into(),
        path: plain.clone(),
        source: VaultSetupSource::GoogleDrive,
      },
      None,
    );
    assert!(refused.is_err());
    assert!(!plain.exists());
  }

  fn adopt_with_preview(path: &Path) -> Result<Option<PathBuf>> {
    let inventory = adoption_inventory(path)?;
    let digest = adoption_content_digest(&inventory.top_level, path)?;
    adopt_existing_repository(path, Some(digest))
  }

  #[test]
  fn tree_fingerprint_detects_a_directory_replaced_by_a_symlink() {
    let directory = TestDirectory::new();
    let vault = existing_repository(&directory.0);
    create_dir_all(vault.join("tree/sub")).expect("tree should be created");
    write(vault.join("tree/sub/file.txt"), "inside\n").expect("nested file should be written");
    let root_directory = open_directory_nofollow(&vault).expect("repository root should open");
    let fingerprint = |name: &str| {
      let mut out = Vec::new();
      fingerprint_tree_at(&root_directory, std::ffi::OsStr::new(name), Path::new(name), &mut out)
        .expect("tree should be fingerprinted");
      out
    };
    let expected = fingerprint("tree");
    assert!(expected == fingerprint("tree"));
    assert_eq!(expected.len(), 3);

    remove_dir_all(vault.join("tree/sub")).expect("subdirectory should be removed");
    std::os::unix::fs::symlink("../../outside", vault.join("tree/sub")).expect("replacement symlink should be created");
    assert!(expected != fingerprint("tree"));
  }

  #[test]
  fn config_overlap_resolves_symlinked_parents() {
    let directory = TestDirectory::new();
    let repository = directory.0.join("repository");
    create_dir_all(&repository).expect("repository should be created");
    let repository = repository.canonicalize().expect("repository should resolve");
    let outside = directory.0.join("outside");
    create_dir_all(&outside).expect("outside folder should be created");
    std::os::unix::fs::symlink(&repository, outside.join("link")).expect("parent link should be created");
    // The config file itself need not exist; its symlinked parent resolves into the repository.
    let config = outside.join("link/custom-name.toml");

    let error = validate_config_outside(&repository, Some(&config))
      .expect_err("config through a symlinked parent should be refused");

    assert!(error.to_string().contains("inside the repository"), "{error}");
  }

  fn mode_of(path: &Path) -> u32 {
    symlink_metadata(path).expect("path should be inspected").mode() & 0o7777
  }

  fn existing_repository(parent: &Path) -> PathBuf {
    let vault = parent.join("existing-repository");
    create_dir_all(vault.join("old")).expect("repository directory should be created");
    create_dir_all(vault.join("public")).expect("public directory should be created");
    git_output(&vault, &["init", "--quiet"]);
    write(vault.join("notes.txt"), "tracked notes\n").expect("tracked note should be written");
    write(vault.join("old/draft.md"), "draft\n").expect("draft should be written");
    write(vault.join("public/keep.md"), "kept\n").expect("public note should be written");
    git_output(&vault, &["add", "--", "notes.txt", "old/draft.md", "public/keep.md"]);
    git_output(
      &vault,
      &[
        "-c",
        "user.name=Test",
        "-c",
        "user.email=test@localhost",
        "commit",
        "--quiet",
        "-m",
        "seed",
      ],
    );
    vault
  }

  fn git_output(path: &Path, arguments: &[&str]) -> std::process::Output {
    Command::new("git")
      .args(arguments)
      .current_dir(path)
      .output()
      .expect("git should run")
  }

  struct TestDirectory(PathBuf);
  static TEST_DIRECTORY_SEQUENCE: AtomicU64 = AtomicU64::new(0);

  impl TestDirectory {
    fn new() -> Self {
      for _ in 0..100 {
        let nonce = SystemTime::now()
          .duration_since(UNIX_EPOCH)
          .expect("clock should be after epoch")
          .as_nanos();
        let sequence = TEST_DIRECTORY_SEQUENCE.fetch_add(1, Ordering::Relaxed);
        let path = temp_dir().join(format!("vault-setup-{}-{nonce}-{sequence}", id()));
        match create_dir(&path) {
          Ok(()) => return Self(path),
          Err(error) if error.kind() == ErrorKind::AlreadyExists => {}
          Err(error) => panic!("test directory should be created: {error}"),
        }
      }
      panic!("could not allocate a unique test directory")
    }
  }

  impl Drop for TestDirectory {
    fn drop(&mut self) {
      let _ = remove_dir_all(&self.0);
    }
  }
}
