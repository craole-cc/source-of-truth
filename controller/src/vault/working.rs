//! Read and edit the local Markdown files behind search results.

use {
  super::{
    MAX_ENTRY_BYTES,
    snapshot::validate_vault_path,
  },
  crate::__internal::prelude::*,
};

#[derive(Clone, Debug)]
pub(super) struct VaultLocation {
  pub(super) dir: PathBuf,
  pub(super) git: PathBuf,
  rel: String,
}

impl VaultLocation {
  pub(super) fn resolve(root: &Path, config: Option<&Path>) -> StdResult<Self, ConfigurationError> {
    let location = sot_configuration::resolve_vault_with_config(root, config)?;
    Ok(Self {
      dir: location.dir,
      git: location.git,
      rel: location.rel,
    })
  }

  #[cfg(test)]
  fn resolve_at(directory: &Path) -> StdResult<Self, Error> {
    let dir = directory
      .canonicalize()
      .map_err(|source| Error::file("The vault directory does not exist", directory, source))?;
    let output = Command::new("git")
      .args(["rev-parse", "--show-toplevel"])
      .current_dir(&dir)
      .output()
      .map_err(|source| Error::file("Could not run Git for the vault", &dir, source))?;
    if !output.status.success() {
      return Err(Error::InvalidVaultSetup(format!(
        "The vault is not inside a git repository: {}",
        dir.display()
      )));
    }
    let git = PathBuf::from(String::from_utf8_lossy(&output.stdout).trim())
      .canonicalize()
      .map_err(|source| Error::file("Could not resolve the Git repository root for the vault", &dir, source))?;
    let rel = dir
      .strip_prefix(&git)
      .map_err(|source| Error::Io {
        context: "The vault is not inside a git repository",
        source: IOError::other(source),
      })?
      .to_string_lossy()
      .into_owned();
    Ok(Self { dir, git, rel })
  }

  pub(super) fn fallback(root: &Path) -> Self {
    Self {
      dir: root.join(DEFAULT_VAULT_ROOT),
      git: root.to_path_buf(),
      rel: DEFAULT_VAULT_ROOT.into(),
    }
  }

  fn pathspec(&self) -> String {
    if self.rel.is_empty() {
      ".".into()
    } else {
      format!(":(literal){}", self.rel)
    }
  }

  fn strip<'a>(&self, git_path: &'a str) -> Option<&'a str> {
    if self.rel.is_empty() {
      Some(git_path)
    } else {
      git_path.strip_prefix(&self.rel)?.strip_prefix('/')
    }
  }
}

pub(super) fn read_entry(loc: &VaultLocation, path: &str) -> StdResult<VaultEntry, String> {
  let (directory, name) = open_parent(loc, path).map_err(|error| error.to_string())?;
  let (content, _) = read_file(&directory, name).map_err(|error| error.to_string())?;
  Ok(entry(path, content))
}

pub(super) fn edit_entry(loc: &VaultLocation, path: String) -> StdResult<VaultDraft, String> {
  let (directory, name) = open_parent(loc, &path).map_err(|error| error.to_string())?;
  let (content, _) = read_file(&directory, name).map_err(|error| error.to_string())?;
  let (header, body) = split_markdown(&content);
  Ok(VaultDraft {
    title: title(header, body, &path),
    path,
    body: body.to_owned(),
    revision: revision(&content),
  })
}

pub(super) fn save_entry(
  loc: &VaultLocation,
  path: &str,
  expected: &str,
  body: &str,
) -> StdResult<VaultEntry, VaultSaveError> {
  let (directory, name) = open_parent(loc, path).map_err(save_error)?;
  let (current, mode) = read_file(&directory, name).map_err(save_error)?;
  if revision(&current) != expected {
    return Err(VaultSaveError::VaultSaveConflict);
  }
  let (header, old_body) = split_markdown(&current);
  let normalized = normalize_newlines(body);
  if normalize_newlines(old_body) == normalized {
    return Ok(entry(path, current));
  }
  let newline = if current.split_once('\n').is_some_and(|(line, _)| line.ends_with('\r')) {
    "\r\n"
  } else {
    "\n"
  };
  let separator = if !header.is_empty() && !header.ends_with('\n') && !normalized.is_empty() {
    newline
  } else {
    ""
  };
  let content = format!("{header}{separator}{}", normalized.replace('\n', newline));
  if content.len() > MAX_ENTRY_BYTES || content.contains('\0') {
    return Err(save_error(Error::InvalidEntryBody));
  }
  replace_file(&directory, name, &current, &content, mode)?;
  Ok(entry(path, content))
}

fn open_parent<'a>(loc: &VaultLocation, path: &'a str) -> Result<(File, &'a str)> {
  validate_vault_path(path).map_err(|reason| Error::InvalidEntryPath { reason })?;
  if path.split('/').any(|part| part.is_empty() || part.starts_with('.')) {
    return Err(Error::InvalidEntryPath {
      reason: "the path must identify a visible Markdown entry".into(),
    });
  }
  let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
  let vault = File::open(&loc.dir).map_err(|source| Error::EntryIo {
    operation: "could not open the vault directory",
    source,
  })?;
  let parent = if parent.is_empty() { "." } else { parent };
  let directory = openat2(
    &vault,
    Path::new(parent),
    OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
    Mode::empty(),
    ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS,
  )
  .map_err(|source| Error::EntryFilesystem {
    operation: "could not open the entry's vault directory",
    source,
  })?;
  Ok((File::from(directory), name))
}

fn read_file(directory: &File, name: &str) -> Result<(String, u32)> {
  let file = openat(
    directory,
    name,
    OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
    Mode::empty(),
  )
  .map(File::from)
  .map_err(|source| Error::EntryFilesystem {
    operation: "could not open the Markdown entry",
    source,
  })?;
  let metadata = file.metadata().map_err(|source| Error::EntryIo {
    operation: "could not inspect the Markdown entry",
    source,
  })?;
  if !metadata.is_file() || metadata.len() > MAX_ENTRY_BYTES as u64 {
    return Err(Error::InvalidEntryFile);
  }
  let mut content = String::new();
  file
    .take((MAX_ENTRY_BYTES + 1) as u64)
    .read_to_string(&mut content)
    .map_err(|source| Error::EntryIo {
      operation: "could not read the Markdown entry",
      source,
    })?;
  if content.len() > MAX_ENTRY_BYTES {
    return Err(Error::InvalidEntryFile);
  }
  Ok((content, metadata.permissions().mode()))
}

fn replace_file(
  directory: &File,
  name: &str,
  expected: &str,
  content: &str,
  mode: u32,
) -> StdResult<(), VaultSaveError> {
  let mut random = [0; 16];
  getrandom(&mut random).map_err(|source| save_error(Error::EntryRandom { source }))?;
  let temporary = format!(".sot-edit-{:032x}.tmp", u128::from_ne_bytes(random));
  let mut file = openat(
    directory,
    temporary.as_str(),
    OFlags::RDWR | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC,
    Mode::RUSR | Mode::WUSR,
  )
  .map(File::from)
  .map_err(|source| {
    save_error(Error::EntryFilesystem {
      operation: "could not create the replacement",
      source,
    })
  })?;
  let outcome = (|| {
    file
      .write_all(content.as_bytes())
      .and_then(|()| file.set_permissions(Permissions::from_mode(mode & 0o777)))
      .and_then(|()| file.sync_all())
      .map_err(|source| {
        save_error(Error::EntryIo {
          operation: "could not write the replacement",
          source,
        })
      })?;
    let (current, _) = read_file(directory, name).map_err(save_error)?;
    if current != expected {
      return Err(VaultSaveError::VaultSaveConflict);
    }
    renameat_with(directory, temporary.as_str(), directory, name, RenameFlags::EXCHANGE).map_err(|source| {
      save_error(Error::EntryFilesystem {
        operation: "could not save the Markdown entry",
        source,
      })
    })
  })();
  if let Err(error) = outcome {
    return match unlinkat(directory, temporary.as_str(), AtFlags::empty()) {
      Ok(()) => Err(error),
      Err(cleanup) => Err(save_error(Error::EntryCleanupAfterFailure {
        temporary,
        cleanup,
        source: Box::new(error),
      })),
    };
  }
  let mut problems = Vec::new();
  match read_file(directory, &temporary) {
    Ok((previous, _)) if previous == expected => {
      unlinkat(directory, temporary.as_str(), AtFlags::empty()).map_err(|source| {
        save_error(Error::EntryCleanup {
          temporary: temporary.clone(),
          published: true,
          source,
        })
      })?;
      return Ok(());
    }
    Ok(_) => {}
    Err(error) => problems.push(error),
  }

  // The exchange keeps the exact file displaced by the save, even if a writer
  // changed it after the revision check. Restore it if the replacement is ours.
  let installed_is_ours = match read_file(directory, name) {
    Ok((installed, _)) => installed == content,
    Err(error) => {
      problems.push(error);
      false
    }
  };
  if installed_is_ours {
    match renameat_with(directory, temporary.as_str(), directory, name, RenameFlags::EXCHANGE) {
      Ok(()) => match read_file(directory, &temporary) {
        Ok((replacement, _)) if replacement == content => {
          let original = if problems.is_empty() {
            VaultSaveError::VaultSaveConflict
          } else {
            save_error(Error::EntryVerificationRestored {
              source: Box::new(problems.remove(0)),
            })
          };
          return match unlinkat(directory, temporary.as_str(), AtFlags::empty()) {
            Ok(()) => Err(original),
            Err(cleanup) => Err(save_error(Error::EntryCleanupAfterFailure {
              temporary,
              cleanup,
              source: Box::new(original),
            })),
          };
        }
        Ok(_) => {}
        Err(error) => problems.push(error),
      },
      Err(source) => problems.push(Error::EntryFilesystem {
        operation: "could not restore the displaced entry",
        source,
      }),
    }
  }
  Err(save_error(Error::EntrySaveRecovery { temporary, problems }))
}

fn save_error(source: Error) -> VaultSaveError {
  VaultSaveError::VaultOperation {
    source: Box::new(source),
  }
}

pub(super) fn overlay_paths(loc: &VaultLocation, commit: Option<&str>) -> StdResult<HashSet<String>, String> {
  let pathspec = loc.pathspec();
  let mut paths = if let Some(commit) = commit {
    git_paths(
      loc,
      &[
        "diff",
        "--no-ext-diff",
        "--no-renames",
        "--name-only",
        "-z",
        commit,
        "--",
        &pathspec,
      ],
    )?
  } else {
    git_paths(loc, &["ls-files", "--cached", "-z", "--", &pathspec])?
  };
  paths.extend(git_paths(
    loc,
    &["ls-files", "--others", "--exclude-standard", "-z", "--", &pathspec],
  )?);
  Ok(paths)
}

fn git_paths(loc: &VaultLocation, arguments: &[&str]) -> StdResult<HashSet<String>, String> {
  let output = Command::new("git")
    .args(arguments)
    .current_dir(&loc.git)
    .output()
    .map_err(|error| err_ctx("Could not list working vault files", error))?;
  if !output.status.success() {
    return Err("Git could not list working vault files.".into());
  }
  Ok(
    output
      .stdout
      .split(|byte| *byte == 0)
      .filter_map(|path| {
        let path = loc.strip(str::from_utf8(path).ok()?)?;
        validate_vault_path(path).ok()?;
        Some(path.to_owned())
      })
      .collect(),
  )
}

pub(super) fn search_paths(loc: &VaultLocation, paths: &HashSet<String>, query: &str) -> Vec<VaultSearchResult> {
  let query = query.trim().to_lowercase();
  let mut matches = paths
    .iter()
    .filter_map(|path| {
      let note = read_entry(loc, path).ok()?;
      let (_, body) = split_markdown(&note.content);
      let title_match = note.title.to_lowercase().contains(&query);
      let snippet = body.lines().find(|line| line.to_lowercase().contains(&query));
      if !title_match
        && snippet.is_none()
        && !note.path.to_lowercase().contains(&query)
        && !note.content.to_lowercase().contains(&query)
      {
        return None;
      }
      Some((
        !title_match,
        VaultSearchResult {
          title: note.title,
          path: note.path,
          snippet: snippet
            .or_else(|| body.lines().find(|line| !line.trim().is_empty()))
            .unwrap_or_default()
            .trim()
            .chars()
            .take(250)
            .collect(),
          score: None,
        },
      ))
    })
    .collect::<Vec<_>>();
  matches.sort_by(|left, right| (left.0, &left.1.path).cmp(&(right.0, &right.1.path)));
  matches.into_iter().map(|(_, result)| result).collect()
}

fn entry(path: &str, content: String) -> VaultEntry {
  let (header, body) = split_markdown(&content);
  VaultEntry {
    title: title(header, body, path),
    path: path.to_owned(),
    content,
  }
}

fn split_markdown(content: &str) -> (&str, &str) {
  let mut lines = content.split_inclusive('\n');
  let Some(first) = lines.next().filter(|line| line.trim_end_matches(['\r', '\n']) == "---") else {
    return ("", content);
  };
  let mut size = first.len();
  for line in lines {
    size += line.len();
    if line.trim_end_matches(['\r', '\n']) == "---" {
      return content.split_at(size);
    }
  }
  ("", content)
}

fn normalize_newlines(value: &str) -> String {
  value.replace("\r\n", "\n").replace('\r', "\n")
}

fn title(header: &str, body: &str, path: &str) -> String {
  header
    .lines()
    .find_map(|line| line.strip_prefix("title:"))
    .map(str::trim)
    .map(|value| value.trim_matches(['\'', '"']))
    .filter(|value| !value.is_empty())
    .or_else(|| body.lines().find_map(|line| line.strip_prefix("# ")).map(str::trim))
    .unwrap_or(path)
    .to_owned()
}

fn revision(content: &str) -> String {
  let bytes = Sha256::digest(content);
  let mut version = String::with_capacity(bytes.len() * 2);
  for byte in bytes {
    write!(version, "{byte:02x}").expect("writing a digest to a string cannot fail");
  }
  version
}

#[cfg(test)]
mod tests {
  use {
    super::{
      VaultLocation,
      overlay_paths,
      read_entry,
      save_entry,
    },
    crate::__internal::prelude::*,
    std::time::{
      SystemTime,
      UNIX_EPOCH,
    },
  };

  struct TestDirectory(PathBuf);

  impl TestDirectory {
    fn new() -> Self {
      let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system time should be after the Unix epoch")
        .as_nanos();
      let path = env::temp_dir().join(format!("sot-vault-test-{}-{timestamp}", std::process::id()));
      fs::create_dir(&path).expect("temporary test directory should be created");
      Self(path)
    }
  }

  impl Drop for TestDirectory {
    fn drop(&mut self) {
      fs::remove_dir_all(&self.0).expect("temporary test directory should be removed");
    }
  }

  fn make_repo(dir: &Path) {
    let status = Command::new("git")
      .args(["init", "-q"])
      .current_dir(dir)
      .status()
      .expect("git init should run");
    assert!(status.success(), "git init should succeed");
  }

  fn commit(dir: &Path) {
    let status = Command::new("git")
      .args(["add", "-A"])
      .current_dir(dir)
      .status()
      .expect("git add should run");
    assert!(status.success(), "git add should succeed");
    let status = Command::new("git")
      .args(["-c", "user.name=t", "-c", "user.email=t@t", "commit", "-qm", "init"])
      .current_dir(dir)
      .status()
      .expect("git commit should run");
    assert!(status.success(), "git commit should succeed");
  }

  fn write_note(path: &Path) {
    fs::create_dir_all(path.parent().expect("note should have a parent")).expect("note directory should be created");
    fs::write(path, "---\ntitle: Note\n---\n# Body\n").expect("note should be written");
  }

  #[test]
  fn fallback_uses_the_configured_sample_vault_root() {
    let root = Path::new("/workspace");

    let location = VaultLocation::fallback(root);

    assert_eq!(location.dir, root.join(DEFAULT_VAULT_ROOT));
    assert_eq!(location.rel, DEFAULT_VAULT_ROOT);
  }

  #[test]
  fn resolves_vault_at_repository_top() {
    let repo = TestDirectory::new();
    make_repo(&repo.0);
    write_note(&repo.0.join("public/note.md"));

    let location = VaultLocation::resolve_at(&repo.0).expect("repository root should resolve");

    assert_eq!(location.rel, "");
    assert_eq!(location.pathspec(), ".");
  }

  #[test]
  fn resolves_vault_in_subdirectory() {
    let repo = TestDirectory::new();
    make_repo(&repo.0);
    let vault = repo.0.join("vault");
    write_note(&vault.join("public/note.md"));

    let location = VaultLocation::resolve_at(&vault).expect("vault subdirectory should resolve");

    assert_eq!(location.rel, "vault");
  }

  #[test]
  fn overlay_paths_are_limited_to_subdirectory_vault() {
    let repo = TestDirectory::new();
    make_repo(&repo.0);
    let vault = repo.0.join("vault");
    write_note(&vault.join("public/note.md"));
    fs::write(repo.0.join("README.md"), "repo readme\n").expect("README should be written");
    commit(&repo.0);
    write_note(&vault.join("public/new.md"));

    let location = VaultLocation::resolve_at(&vault).expect("vault subdirectory should resolve");
    let paths = overlay_paths(&location, None).expect("vault paths should be listed");

    assert!(paths.contains("public/note.md"));
    assert!(paths.contains("public/new.md"));
    assert!(!paths.contains("README.md"));
  }

  #[test]
  fn overlay_paths_treat_pathspec_magic_in_vault_name_as_literal() {
    let repo = TestDirectory::new();
    make_repo(&repo.0);
    let vault = repo.0.join(":(glob)vault[1]*");
    let sibling = repo.0.join("vault1-other");
    write_note(&vault.join("public/note.md"));
    write_note(&sibling.join("public/unrelated.md"));
    commit(&repo.0);
    write_note(&vault.join("public/new.md"));
    write_note(&sibling.join("public/unrelated-new.md"));
    fs::write(vault.join("public/note.md"), "selected edit\n").expect("selected note should be edited");
    fs::write(sibling.join("public/unrelated.md"), "sibling edit\n").expect("sibling note should be edited");

    let location = VaultLocation::resolve_at(&vault).expect("vault with pathspec characters should resolve");
    let paths = overlay_paths(&location, None).expect("vault paths should be listed");

    assert!(paths.contains("public/note.md"));
    assert!(paths.contains("public/new.md"));
    assert!(!paths.contains("public/unrelated.md"));
    assert!(!paths.contains("public/unrelated-new.md"));

    let changed = overlay_paths(&location, Some("HEAD")).expect("changed vault paths should be listed");
    assert!(changed.contains("public/note.md"));
    assert!(!changed.contains("public/unrelated.md"));
  }

  #[test]
  fn overlay_paths_list_top_level_vault() {
    let repo = TestDirectory::new();
    make_repo(&repo.0);
    write_note(&repo.0.join("public/note.md"));
    commit(&repo.0);
    write_note(&repo.0.join("public/new.md"));

    let location = VaultLocation::resolve_at(&repo.0).expect("repository root should resolve");
    let paths = overlay_paths(&location, None).expect("vault paths should be listed");

    assert!(paths.contains("public/note.md"));
    assert!(paths.contains("public/new.md"));
  }

  #[test]
  fn reads_entry_from_subdirectory_vault() {
    let repo = TestDirectory::new();
    make_repo(&repo.0);
    let vault = repo.0.join("vault");
    write_note(&vault.join("public/note.md"));

    let location = VaultLocation::resolve_at(&vault).expect("vault subdirectory should resolve");

    assert!(read_entry(&location, "public/note.md").is_ok());
  }

  #[test]
  fn save_keeps_typed_filesystem_failure_and_conflict_separate() {
    let repo = TestDirectory::new();
    make_repo(&repo.0);
    write_note(&repo.0.join("public/note.md"));
    let location = VaultLocation::resolve_at(&repo.0).unwrap();
    let missing = save_entry(&location, "public/missing.md", "revision", "body").unwrap_err();
    assert!(matches!(&missing, VaultSaveError::VaultOperation { source } if source.source().is_some()));
    let conflict = save_entry(&location, "public/note.md", "wrong-revision", "body").unwrap_err();
    assert!(matches!(conflict, VaultSaveError::VaultSaveConflict));
  }

  #[test]
  fn rejects_directory_outside_git_repository() {
    let directory = TestDirectory::new();

    let error = VaultLocation::resolve_at(&directory.0).expect_err("directory should not resolve");

    assert!(error.to_string().contains("not inside a git repository"));
  }

  #[test]
  fn directory_resolution_errors_preserve_the_filesystem_source() {
    let directory = TestDirectory::new();
    let missing = directory.0.join("missing-vault");

    let error = VaultLocation::resolve_at(&missing).expect_err("missing directory should not resolve");

    assert!(error.to_string().starts_with("The vault directory does not exist:"));
    let source = match error {
      Error::File { source, .. } => source,
      other => panic!("unexpected resolution error: {other}"),
    };
    assert_eq!(source.kind(), ErrorKind::NotFound);
  }
}
