//! Working-tree CRUD over the local Markdown files behind search
//! results (§2.7): read, edit, save, delete, the overlay, and search.
//!
//! Saves reconcile through the §3.6 three-way merge; deletes follow
//! §3.7 (git history is the undo).
//!
//! The filesystem discipline is unchanged from the engine original:
//! `openat2(BENEATH | NO_SYMLINKS)` traversal, `O_NOFOLLOW` reads, and
//! an exchange-rename save that re-verifies before publishing.

use {
  crate::{
    __internal::prelude::*,
    diff3,
    frontmatter,
  },
  api::{
    Draft,
    Entry,
    EntryId,
    Hit,
    Revision,
    Visibility,
  },
  configuration::DEFAULT_VAULT_ROOT,
  miette::Diagnostic,
  sha2::{
    Digest,
    Sha256,
  },
  std::{
    fmt::Write as _,
    fs::{
      File,
      Permissions,
    },
    io::{
      Read,
      Write as _,
    },
    os::unix::fs::PermissionsExt,
    path::Component,
    process::{
      Command,
      ExitStatus,
    },
  },
};

/// Size ceiling for one entry, aligned with the engine's snapshot
/// readers (`engine::vault::MAX_ENTRY_BYTES`).
const MAX_ENTRY_BYTES: usize = 2_000_000;

/// Failures of working-tree operations. Messages match the engine
/// originals so the web boundary (`web_message() = to_string()`) is
/// unchanged for pages.
#[derive(Debug, thiserror::Error, Diagnostic)]
pub enum Error {
  /// The path does not identify a visible Markdown entry.
  #[error("invalid vault entry path: {reason}")]
  #[diagnostic(
    code(content::working::invalid_entry_path),
    help("Choose a visible Markdown entry inside the vault.")
  )]
  InvalidEntryPath {
    /// Why the path was rejected.
    reason: String,
  },
  /// A plain-I/O step of an entry operation failed.
  #[error("{operation}")]
  #[diagnostic(
    code(content::working::entry_io),
    help("Check the entry and filesystem permissions.")
  )]
  EntryIo {
    /// What the operation was doing.
    operation: &'static str,
    /// The I/O failure.
    #[source]
    source: std::io::Error,
  },
  /// A descriptor-relative filesystem call failed.
  #[error("{operation}")]
  #[diagnostic(
    code(content::working::entry_filesystem),
    help("Check the entry and filesystem permissions.")
  )]
  EntryFilesystem {
    /// What the operation was doing.
    operation: &'static str,
    /// The filesystem failure.
    #[source]
    source: rustix::io::Errno,
  },
  /// The entry is not a regular file within the size limit.
  #[error("the entry must be a regular Markdown file within the size limit")]
  #[diagnostic(
    code(content::working::invalid_entry_file),
    help("Choose a regular Markdown entry within the size limit.")
  )]
  InvalidEntryFile,
  /// The submitted body is too large or contains a NUL byte.
  #[error("the Markdown body is too large or contains a NUL byte")]
  #[diagnostic(
    code(content::working::invalid_entry_body),
    help("Reduce the body size and remove NUL bytes.")
  )]
  InvalidEntryBody,
  /// The save could not draw randomness for its temporary name.
  #[error("could not prepare a save")]
  #[diagnostic(
    code(content::working::entry_random),
    help("Check operating system randomness and retry.")
  )]
  EntryRandom {
    /// The randomness failure.
    #[source]
    source: getrandom::Error,
  },
  /// Verification failed and the temporary entry could not be cleaned.
  #[error("the entry could not be verified or restored after save; a file remains at {temporary}")]
  #[diagnostic(
    code(content::working::entry_save_recovery),
    help("Inspect the recovery file before retrying.")
  )]
  EntrySaveRecovery {
    /// Path of the leftover temporary entry (directory-relative).
    temporary: String,
    /// Failures encountered while recovering.
    #[related]
    problems: Vec<Self>,
  },
  /// A save raced another writer; the original was put back.
  #[error("the original entry was restored after save verification failed")]
  #[diagnostic(
    code(content::working::entry_verification_restored),
    help("Inspect the cause before retrying.")
  )]
  EntryVerificationRestored {
    /// The failure that triggered the restore.
    #[source]
    #[diagnostic_source]
    source: Box<dyn Diagnostic + Send + Sync>,
  },
  /// The temporary entry could not be removed after a failed publish.
  #[error("could not remove temporary entry {temporary}; saved: {published}")]
  #[diagnostic(
    code(content::working::entry_cleanup),
    help("Inspect the temporary entry before removing it.")
  )]
  EntryCleanup {
    /// Path of the temporary entry (directory-relative).
    temporary: String,
    /// Whether the replacement was published before cleanup failed.
    published: bool,
    /// The cleanup failure.
    #[source]
    source: rustix::io::Errno,
  },
  /// The save failed and its temporary entry could not be removed.
  #[error("save failed and temporary entry {temporary} could not be removed: {cleanup}")]
  #[diagnostic(
    code(content::working::entry_cleanup_after_failure),
    help("Inspect the temporary entry before removing it.")
  )]
  EntryCleanupAfterFailure {
    /// Path of the temporary entry (directory-relative).
    temporary: String,
    /// The cleanup failure.
    cleanup: rustix::io::Errno,
    /// The failure that triggered cleanup.
    #[source]
    #[diagnostic_source]
    source: Box<dyn Diagnostic + Send + Sync>,
  },
  /// The path fails the vault-entry path rules.
  #[error("entry path is invalid")]
  #[diagnostic(
    code(content::working::entry_path_invalid),
    help("Choose a visible Markdown entry inside the vault.")
  )]
  EntryPathInvalid,
  /// The path is absolute or leaves the vault.
  #[error("entry path must be a relative vault path")]
  #[diagnostic(
    code(content::working::entry_path_not_relative),
    help("Choose a path relative to the vault root.")
  )]
  EntryPathNotRelative,
  /// The path is not Markdown.
  #[error("entry path must identify a Markdown file")]
  #[diagnostic(
    code(content::working::entry_path_not_markdown),
    help("Choose a .md or .markdown file.")
  )]
  EntryPathNotMarkdown,
  /// Git could not be spawned to list working files.
  #[error("could not list the working vault files")]
  #[diagnostic(
    code(content::working::git_list),
    help("Check the filesystem or operating-system state, then retry.")
  )]
  GitList {
    /// The spawn or I/O failure.
    #[source]
    source: std::io::Error,
  },
  /// Git exited unsuccessfully while listing working files.
  #[error("Git could not list working vault files.")]
  #[diagnostic(
    code(content::working::git_list_failed),
    help("Inspect the Git repository status and retry.")
  )]
  GitListFailed {
    /// Git's exit status.
    status: ExitStatus,
  },
  /// A plain-I/O step failed with context.
  #[error("{context}: {}", path.display())]
  #[diagnostic(
    code(content::working::file),
    help("Check the file path and permissions, then retry.")
  )]
  File {
    /// What the operation was doing.
    context: &'static str,
    /// The path involved.
    path: PathBuf,
    /// The I/O failure.
    #[source]
    source: std::io::Error,
  },
  /// A contextual I/O step failed.
  #[error("{context}")]
  #[diagnostic(
    code(content::working::io),
    help("Check the filesystem or operating-system state, then retry.")
  )]
  Io {
    /// What the operation was doing.
    context: &'static str,
    /// The I/O failure.
    #[source]
    source: std::io::Error,
  },
  /// The vault is not inside a git repository.
  #[error("{0}")]
  #[diagnostic(
    code(content::working::vault_setup),
    help("Correct the vault setup details and retry.")
  )]
  VaultSetup(String),
  /// The entry does not exist.
  #[error("the entry does not exist")]
  #[diagnostic(code(content::working::entry_not_found), help("Choose an existing entry."))]
  EntryNotFound,
  /// The document's frontmatter is missing or malformed.
  #[error("frontmatter: {0}")]
  #[diagnostic(
    code(content::working::entry_frontmatter),
    help("Repair the frontmatter fence and YAML.")
  )]
  EntryFrontmatter(String),
  /// The document omits fields the entry contract requires.
  #[error("frontmatter: required field is missing: {0}")]
  #[diagnostic(code(content::working::entry_missing_fields), help("Add the missing fields."))]
  EntryMissingFields(String),
  /// The document's visibility disagrees with the authorized value.
  #[error("frontmatter: visibility {found} does not match the authorized {expected}")]
  #[diagnostic(
    code(content::working::entry_visibility_mismatch),
    help("Submit the visibility the guard authorized for this write.")
  )]
  EntryVisibilityMismatch {
    /// Visibility found in the document.
    found: String,
    /// Visibility the caller's authorization covered.
    expected: String,
  },
}

impl Error {
  #[cfg(test)]
  fn file(context: &'static str, path: &Path, source: std::io::Error) -> Self {
    Self::File {
      context,
      path: path.to_path_buf(),
      source,
    }
  }
}

/// Failures of [`save_entry`]: either the save-time reconciliation
/// conflict of §3.6 (carrying both sides for a structured 409) or an
/// operational [`Error`].
#[derive(Debug, thiserror::Error, Diagnostic)]
pub enum SaveError {
  /// The entry changed since it was opened (§3.6).
  #[error("the entry changed since it was opened")]
  #[diagnostic(
    code(content::working::save_conflict),
    help("Preserve your changes and reload the entry.")
  )]
  Conflict {
    /// The stored content at conflict time (may be empty when the
    /// racing writer could not be read back).
    current: String,
    /// Revision of `current`.
    current_revision: String,
    /// The content the caller submitted (never dropped, §3.6).
    submitted: String,
  },
  /// An operational failure.
  #[error(transparent)]
  #[diagnostic(transparent)]
  Operation(#[from] Error),
}

/// Result of a successful save: the stored entry plus whether a
/// three-way merge reconciled it (§3.6).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct SaveOutcome {
  /// The entry as stored.
  pub entry: Entry,
  /// Whether the save was reconciled through [`diff3::merge`].
  pub merged: bool,
}

/// The vault's location inside its git repository.
#[derive(Clone, Debug)]
pub struct VaultLocation {
  /// Vault root directory (absolute).
  pub dir: PathBuf,
  /// Git working tree containing the vault (absolute).
  pub git: PathBuf,
  /// Vault path relative to the repository root ("" at the top).
  rel: String,
}

impl VaultLocation {
  /// Resolves the selected vault through the configuration (§1.8 rung 1).
  ///
  /// # Errors
  ///
  /// The configuration's resolution failure.
  pub fn resolve(root: &Path, config: Option<&Path>) -> Result<Self, configuration::ConfigurationError> {
    let location = configuration::resolve_vault_with_config(root, config)?;
    Ok(Self::from_configuration(&location))
  }

  /// Wraps an already-resolved configuration location (the
  /// additional vault sources of §6 D3 resolve through the same
  /// configuration selection as the canonical vault).
  #[must_use]
  pub fn from_configuration(location: &configuration::VaultLocation) -> Self {
    Self {
      dir: location.dir.clone(),
      git: location.git.clone(),
      rel: location.rel.clone(),
    }
  }

  /// The configured default vault under `root`, used before the
  /// configuration resolves.
  #[must_use]
  pub fn fallback(root: &Path) -> Self {
    Self {
      dir: root.join(DEFAULT_VAULT_ROOT),
      git: root.to_path_buf(),
      rel: DEFAULT_VAULT_ROOT.into(),
    }
  }

  #[cfg(test)]
  fn resolve_at(directory: &Path) -> Result<Self, Error> {
    let dir = directory
      .canonicalize()
      .map_err(|source| Error::file("The vault directory does not exist", directory, source))?;
    let output = Command::new("git")
      .args(["rev-parse", "--show-toplevel"])
      .current_dir(&dir)
      .output()
      .map_err(|source| Error::file("Could not run Git for the vault", &dir, source))?;
    if !output.status.success() {
      return Err(Error::VaultSetup(format!(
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
        source: std::io::Error::other(source),
      })?
      .to_string_lossy()
      .into_owned();
    Ok(Self { dir, git, rel })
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

/// Reads one entry, including its revision and fail-closed visibility.
///
/// # Errors
///
/// Path validation, missing entry, or filesystem failures.
pub fn read_entry(loc: &VaultLocation, path: &str) -> Result<Entry, Error> {
  let (directory, name) = open_parent(loc, path)?;
  let (content, _) = read_file(&directory, name).map_err(|error| match error {
    Error::EntryFilesystem { source, .. } if source == rustix::io::Errno::NOENT => Error::EntryNotFound,
    other => other,
  })?;
  Ok(entry(path, content))
}

/// Loads an entry for editing: body without frontmatter plus the
/// revision the editor must save against.
///
/// # Errors
///
/// As [`read_entry`].
pub fn edit_entry(loc: &VaultLocation, path: String) -> Result<Draft, Error> {
  let (directory, name) = open_parent(loc, &path)?;
  let (content, _) = read_file(&directory, name)?;
  let (header, body) = split_markdown(&content);
  let title = title(header, body, &path);
  Ok(Draft {
    id: EntryId::new(path),
    title,
    body: body.to_owned(),
    revision: Some(Revision::new(revision(&content))),
    base: None,
    visibility: visibility(&content),
    source: None,
  })
}

/// Saves an entry body under `path`.
///
/// * `base` absent → strict compare-and-swap on `expected` (the default for API/AI clients, §3.6).
/// * `base` present and the revision still matches → straight save.
/// * `base` present and diverged → [`diff3::merge`] of `base`/current/submitted bodies; non-overlapping edits write the
///   merged content ([`SaveOutcome::merged`]), overlapping edits fail with [`SaveError::Conflict`] carrying both sides.
///
/// # Errors
///
/// [`SaveError::Conflict`] on a stale save, operational failures as
/// [`SaveError::Operation`].
pub fn save_entry(
  loc: &VaultLocation,
  path: &str,
  expected: &str,
  body: &str,
  base: Option<&str>,
) -> Result<SaveOutcome, SaveError> {
  let (directory, name) = open_parent(loc, path).map_err(SaveError::Operation)?;
  let (current, mode) = read_file(&directory, name).map_err(SaveError::Operation)?;
  let normalized = normalize_newlines(body);
  let reconciled = revision(&current) != expected;
  let (header, current_body) = split_markdown(&current);
  let merged = match (reconciled, base) {
    // Revision matches: the stored body is the editor's base.
    (false, _) => normalized,
    // Diverged without a base: strict compare-and-swap (§3.6).
    (true, None) => return Err(conflict(&current, body)),
    (true, Some(base)) => {
      let base = normalize_newlines(base);
      // The editor's loaded content may be a body or the full file;
      // merge bodies either way (§3.6).
      let (_, base) = split_markdown(&base);
      let current_body = normalize_newlines(current_body);
      if current_body == normalized {
        // The submitted body is already what is stored.
        return Ok(SaveOutcome {
          entry: entry(path, current),
          merged: true,
        });
      }
      diff3::merge(base, &current_body, &normalized).map_err(|_| conflict(&current, body))?
    }
  };
  if reconciled && merged == current_body {
    // Nothing to write (the editor's body is unchanged).
    return Ok(SaveOutcome {
      entry: entry(path, current),
      merged: false,
    });
  }
  let newline = if current.split_once('\n').is_some_and(|(line, _)| line.ends_with('\r')) {
    "\r\n"
  } else {
    "\n"
  };
  let separator = if !header.is_empty() && !header.ends_with('\n') && !merged.is_empty() {
    newline
  } else {
    ""
  };
  let content = format!("{header}{separator}{}", merged.replace('\n', newline));
  if content.len() > MAX_ENTRY_BYTES || content.contains('\0') {
    return Err(SaveError::Operation(Error::InvalidEntryBody));
  }
  replace_file(&directory, name, &current, &content, mode).map_err(|error| resubmit(error, &directory, name, body))?;
  Ok(SaveOutcome {
    entry: entry(path, content),
    merged: reconciled,
  })
}

/// Creates a new entry from complete Markdown, frontmatter included
/// (§3.4 `POST /entries`).
///
/// The document must carry every contract field and a visibility equal
/// to `expected_visibility` — the value the guard authorized for this
/// write. An existing target is a revision conflict, never an overwrite.
///
/// # Errors
/// Invalid paths, malformed or incomplete frontmatter, a visibility
/// mismatch, an existing entry, or filesystem failures.
pub fn create_entry(
  loc: &VaultLocation,
  path: &str,
  content: &str,
  expected_visibility: Visibility,
) -> Result<SaveOutcome, SaveError> {
  let (directory, name) = open_parent(loc, path).map_err(SaveError::Operation)?;
  if content.len() > MAX_ENTRY_BYTES || content.contains('\0') {
    return Err(SaveError::Operation(Error::InvalidEntryBody));
  }
  let parsed =
    frontmatter::parse(content).map_err(|error| SaveError::Operation(Error::EntryFrontmatter(error.to_string())))?;
  if parsed.visibility != expected_visibility {
    return Err(SaveError::Operation(Error::EntryVisibilityMismatch {
      found: parsed.visibility.as_str().to_owned(),
      expected: expected_visibility.as_str().to_owned(),
    }));
  }
  let (header, _) = split_markdown(content);
  let missing: Vec<&str> = crate::validate::REQUIRED_FIELDS
    .into_iter()
    .filter(|field| !has_field(header, field))
    .collect();
  if !missing.is_empty() {
    return Err(SaveError::Operation(Error::EntryMissingFields(missing.join(", "))));
  }
  match read_file(&directory, name) {
    Ok((current, _)) => {
      return Err(SaveError::Conflict {
        current_revision: revision(&current),
        current,
        submitted: content.to_owned(),
      });
    }
    Err(error @ Error::EntryFilesystem { .. }) if matches!(&error, Error::EntryFilesystem { source, .. } if *source == rustix::io::Errno::NOENT) =>
      {}
    Err(error) => return Err(SaveError::Operation(error)),
  }
  create_file(&directory, name, content)?;
  Ok(SaveOutcome {
    entry: entry(path, content.to_owned()),
    merged: false,
  })
}

/// Publishes a brand-new entry: a temporary file, then a no-replace
/// rename so a racing creator wins the conflict instead of losing data.
fn create_file(directory: &File, name: &str, content: &str) -> Result<(), SaveError> {
  let mut random = [0; 16];
  getrandom::getrandom(&mut random).map_err(|source| SaveError::Operation(Error::EntryRandom { source }))?;
  let temporary = format!(".new-{:032x}.tmp", u128::from_ne_bytes(random));
  let mut file = rustix::fs::openat(
    directory,
    temporary.as_str(),
    rustix::fs::OFlags::RDWR | rustix::fs::OFlags::CREATE | rustix::fs::OFlags::EXCL | rustix::fs::OFlags::CLOEXEC,
    rustix::fs::Mode::RUSR | rustix::fs::Mode::WUSR,
  )
  .map(File::from)
  .map_err(|source| {
    SaveError::Operation(Error::EntryFilesystem {
      operation: "could not create the Markdown entry",
      source,
    })
  })?;
  let outcome = (|| {
    file
      .write_all(content.as_bytes())
      .and_then(|()| file.set_permissions(Permissions::from_mode(0o644)))
      .and_then(|()| file.sync_all())
      .map_err(|source| {
        SaveError::Operation(Error::EntryIo {
          operation: "could not write the Markdown entry",
          source,
        })
      })?;
    drop(file);
    match rustix::fs::renameat_with(
      directory,
      temporary.as_str(),
      directory,
      name,
      rustix::fs::RenameFlags::NOREPLACE,
    ) {
      Ok(()) => Ok(()),
      Err(source) if source == rustix::io::Errno::EXIST => {
        let (current, _) = read_file(directory, name).map_err(SaveError::Operation)?;
        Err(SaveError::Conflict {
          current_revision: revision(&current),
          current,
          submitted: String::new(),
        })
      }
      Err(source) => Err(SaveError::Operation(Error::EntryFilesystem {
        operation: "could not publish the Markdown entry",
        source,
      })),
    }
  })();
  if outcome.is_err() {
    let _ = rustix::fs::unlinkat(directory, temporary.as_str(), rustix::fs::AtFlags::empty());
  }
  outcome
}

/// Rewrites the header's top-level `visibility:` line, inserting it
/// after the opening fence when the field is absent.
fn replace_visibility(header: &str, to: Visibility, newline: &str) -> String {
  let lines: Vec<&str> = header.lines().collect();
  if let Some(index) = lines
    .iter()
    .position(|line| line.split_once(':').is_some_and(|(key, _)| key == "visibility"))
  {
    return lines
      .iter()
      .enumerate()
      .map(|(position, line)| {
        if position == index {
          format!("visibility: {}{newline}", to.as_str())
        } else {
          format!("{line}{newline}")
        }
      })
      .collect();
  }
  let mut out = String::new();
  for (position, line) in lines.iter().enumerate() {
    out.push_str(line);
    out.push_str(newline);
    if position == 0 {
      out.push_str("visibility: ");
      out.push_str(to.as_str());
      out.push_str(newline);
    }
  }
  out
}

/// Promotes or demotes an entry's visibility (§3.4 `PATCH`): a strict
/// compare-and-swap on the entry's revision, rewriting only the
/// frontmatter flag.
///
/// # Errors
/// A missing entry, an entry without frontmatter, a revision conflict,
/// or filesystem failures.
pub fn set_visibility(loc: &VaultLocation, path: &str, to: Visibility, expected: &str) -> Result<Entry, SaveError> {
  let (directory, name) = open_parent(loc, path).map_err(SaveError::Operation)?;
  let (current, mode) = read_file(&directory, name).map_err(|error| match error {
    Error::EntryFilesystem { source, .. } if source == rustix::io::Errno::NOENT => {
      SaveError::Operation(Error::EntryNotFound)
    }
    other => SaveError::Operation(other),
  })?;
  let current_revision = revision(&current);
  if current_revision != expected {
    return Err(SaveError::Conflict {
      current_revision,
      current,
      submitted: String::new(),
    });
  }
  let (header, body) = split_markdown(&current);
  if header.is_empty() {
    return Err(SaveError::Operation(Error::EntryFrontmatter(
      "entry does not open with a frontmatter fence".into(),
    )));
  }
  let newline = if current.split_once('\n').is_some_and(|(line, _)| line.ends_with('\r')) {
    "\r\n"
  } else {
    "\n"
  };
  let header = replace_visibility(header, to, newline);
  let separator = if !header.ends_with('\n') && !body.is_empty() {
    newline
  } else {
    ""
  };
  let content = format!("{header}{separator}{body}");
  if content.len() > MAX_ENTRY_BYTES || content.contains('\0') {
    return Err(SaveError::Operation(Error::InvalidEntryBody));
  }
  replace_file(&directory, name, &current, &content, mode).map_err(|error| resubmit(error, &directory, name, ""))?;
  Ok(entry(path, content))
}

/// Removes an entry (§3.7): the file is gone from the working tree,
/// the overlay drops it from search, and git history is the undo.
///
/// # Errors
///
/// Path validation, a missing entry, or filesystem failures.
pub fn delete_entry(loc: &VaultLocation, path: &str) -> Result<(), Error> {
  let (directory, name) = open_parent(loc, path)?;
  read_file(&directory, name).map_err(|error| match error {
    Error::EntryFilesystem { source, .. } if source == rustix::io::Errno::NOENT => Error::EntryNotFound,
    other => other,
  })?;
  rustix::fs::unlinkat(&directory, name, rustix::fs::AtFlags::empty()).map_err(|source| {
    if source == rustix::io::Errno::NOENT {
      Error::EntryNotFound
    } else {
      Error::EntryFilesystem {
        operation: "could not remove the Markdown entry",
        source,
      }
    }
  })
}

/// Fills a conflict's `submitted` payload, observing the stored entry
/// when the racing writer left the conflict's `current` empty.
fn resubmit(error: SaveError, directory: &File, name: &str, submitted: &str) -> SaveError {
  match error {
    SaveError::Conflict { current, .. } if current.is_empty() => {
      let observed = match read_file(directory, name) {
        Ok((content, _)) => content,
        Err(_) => String::new(),
      };
      SaveError::Conflict {
        current_revision: revision(&observed),
        current: observed,
        submitted: submitted.to_owned(),
      }
    }
    SaveError::Conflict {
      current,
      current_revision,
      ..
    } => SaveError::Conflict {
      current,
      current_revision,
      submitted: submitted.to_owned(),
    },
    operation @ SaveError::Operation(_) => operation,
  }
}

/// True when the frontmatter header carries a top-level `field:` key.
fn has_field(header: &str, field: &str) -> bool {
  header
    .lines()
    .any(|line| line.split_once(':').is_some_and(|(key, _)| key == field))
}

fn conflict(current: &str, submitted: &str) -> SaveError {
  SaveError::Conflict {
    current: current.to_owned(),
    current_revision: revision(current),
    submitted: submitted.to_owned(),
  }
}

fn open_parent<'a>(loc: &VaultLocation, path: &'a str) -> Result<(File, &'a str), Error> {
  validate_vault_path(path)?;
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
  let directory = rustix::fs::openat2(
    &vault,
    Path::new(parent),
    rustix::fs::OFlags::RDONLY | rustix::fs::OFlags::DIRECTORY | rustix::fs::OFlags::CLOEXEC,
    rustix::fs::Mode::empty(),
    rustix::fs::ResolveFlags::BENEATH | rustix::fs::ResolveFlags::NO_SYMLINKS,
  )
  .map_err(|source| Error::EntryFilesystem {
    operation: "could not open the entry's vault directory",
    source,
  })?;
  Ok((File::from(directory), name))
}

fn read_file(directory: &File, name: &str) -> Result<(String, u32), Error> {
  let file = rustix::fs::openat(
    directory,
    name,
    rustix::fs::OFlags::RDONLY
      | rustix::fs::OFlags::NOFOLLOW
      | rustix::fs::OFlags::NONBLOCK
      | rustix::fs::OFlags::CLOEXEC,
    rustix::fs::Mode::empty(),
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

#[allow(clippy::too_many_lines)]
fn replace_file(directory: &File, name: &str, expected: &str, content: &str, mode: u32) -> Result<(), SaveError> {
  let mut random = [0; 16];
  getrandom::getrandom(&mut random).map_err(|source| SaveError::Operation(Error::EntryRandom { source }))?;
  let temporary = format!(".edit-{:032x}.tmp", u128::from_ne_bytes(random));
  let mut file = rustix::fs::openat(
    directory,
    temporary.as_str(),
    rustix::fs::OFlags::RDWR | rustix::fs::OFlags::CREATE | rustix::fs::OFlags::EXCL | rustix::fs::OFlags::CLOEXEC,
    rustix::fs::Mode::RUSR | rustix::fs::Mode::WUSR,
  )
  .map(File::from)
  .map_err(|source| {
    SaveError::Operation(Error::EntryFilesystem {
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
        SaveError::Operation(Error::EntryIo {
          operation: "could not write the replacement",
          source,
        })
      })?;
    let (current, _) = read_file(directory, name).map_err(SaveError::Operation)?;
    if current != expected {
      return Err(SaveError::Conflict {
        current_revision: revision(&current),
        current,
        submitted: String::new(),
      });
    }
    rustix::fs::renameat_with(
      directory,
      temporary.as_str(),
      directory,
      name,
      rustix::fs::RenameFlags::EXCHANGE,
    )
    .map_err(|source| {
      SaveError::Operation(Error::EntryFilesystem {
        operation: "could not save the Markdown entry",
        source,
      })
    })
  })();
  if let Err(error) = outcome {
    return match rustix::fs::unlinkat(directory, temporary.as_str(), rustix::fs::AtFlags::empty()) {
      Ok(()) => Err(error),
      Err(cleanup) => Err(SaveError::Operation(Error::EntryCleanupAfterFailure {
        temporary,
        cleanup,
        source: Box::new(error),
      })),
    };
  }
  let mut problems = Vec::new();
  match read_file(directory, &temporary) {
    Ok((previous, _)) if previous == expected => {
      rustix::fs::unlinkat(directory, temporary.as_str(), rustix::fs::AtFlags::empty()).map_err(|source| {
        SaveError::Operation(Error::EntryCleanup {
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
    match rustix::fs::renameat_with(
      directory,
      temporary.as_str(),
      directory,
      name,
      rustix::fs::RenameFlags::EXCHANGE,
    ) {
      Ok(()) => match read_file(directory, &temporary) {
        Ok((replacement, _)) if replacement == content => {
          let original = if problems.is_empty() {
            SaveError::Conflict {
              current: String::new(),
              current_revision: String::new(),
              submitted: String::new(),
            }
          } else {
            SaveError::Operation(Error::EntryVerificationRestored {
              source: Box::new(problems.remove(0)),
            })
          };
          return match rustix::fs::unlinkat(directory, temporary.as_str(), rustix::fs::AtFlags::empty()) {
            Ok(()) => Err(original),
            Err(cleanup) => Err(SaveError::Operation(Error::EntryCleanupAfterFailure {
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
  Err(SaveError::Operation(Error::EntrySaveRecovery { temporary, problems }))
}

/// The set of vault-relative Markdown paths touched by the working tree:
/// tracked files changed against `commit` (or all tracked files) plus
/// untracked, non-ignored files.
///
/// # Errors
///
/// Git listing failures or invalid paths.
pub fn overlay_paths(loc: &VaultLocation, commit: Option<&str>) -> Result<HashSet<String>, Error> {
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

fn git_paths(loc: &VaultLocation, arguments: &[&str]) -> Result<HashSet<String>, Error> {
  let output = Command::new("git")
    .args(arguments)
    .current_dir(&loc.git)
    .output()
    .map_err(|source| Error::GitList { source })?;
  if !output.status.success() {
    return Err(Error::GitListFailed { status: output.status });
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

/// Scans `paths` for `query`, title-first then path order; each hit
/// carries its entry's fail-closed visibility for authorization
/// post-filtering (§3.3).
#[must_use]
pub fn search_paths<H: std::hash::BuildHasher>(
  loc: &VaultLocation,
  paths: &HashSet<String, H>,
  query: &str,
) -> Vec<Hit> {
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
        && !note.id.as_str().to_lowercase().contains(&query)
        && !note.content.to_lowercase().contains(&query)
      {
        return None;
      }
      Some((
        !title_match,
        Hit {
          title: note.title,
          id: note.id,
          snippet: snippet
            .or_else(|| body.lines().find(|line| !line.trim().is_empty()))
            .unwrap_or_default()
            .trim()
            .chars()
            .take(250)
            .collect(),
          score: None,
          visibility: note.visibility,
          source: None,
        },
      ))
    })
    .collect::<Vec<_>>();
  matches.sort_by(|left, right| (left.0, left.1.id.as_str()).cmp(&(right.0, right.1.id.as_str())));
  matches.into_iter().map(|(_, result)| result).collect()
}

fn entry(path: &str, content: String) -> Entry {
  let (header, body) = split_markdown(&content);
  let title = title(header, body, path);
  let revision = Revision::new(revision(&content));
  let visibility = visibility(&content);
  Entry {
    id: EntryId::new(path),
    title,
    content,
    revision,
    visibility,
    source: None,
  }
}

/// Fail-closed visibility: unparseable frontmatter reads as private.
fn visibility(content: &str) -> Visibility {
  match frontmatter::parse(content) {
    Ok(parsed) => parsed.visibility,
    Err(_) => Visibility::Private,
  }
}

fn validate_vault_path(path: &str) -> Result<(), Error> {
  if path.is_empty() || path.len() > 8192 || path.contains('\0') || path.contains('\\') {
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
  if !candidate
    .extension()
    .is_some_and(|extension| extension.eq_ignore_ascii_case("md") || extension.eq_ignore_ascii_case("markdown"))
  {
    return Err(Error::EntryPathNotMarkdown);
  }
  Ok(())
}

/// Splits a frontmatter header from the Markdown body.
///
/// Returns `("", content)` when the document does not open with a
/// frontmatter fence; the header includes both fences and the closing
/// newline, so `header + body` reconstructs the document.
#[must_use]
pub fn split_markdown(content: &str) -> (&str, &str) {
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
      Error,
      VaultLocation,
      create_entry,
      delete_entry,
      edit_entry,
      overlay_paths,
      read_entry,
      save_entry,
      set_visibility,
    },
    crate::diff3,
    api::Revision,
    configuration::DEFAULT_VAULT_ROOT,
    std::{
      fs,
      path::{
        Path,
        PathBuf,
      },
      process::Command,
      time::{
        SystemTime,
        UNIX_EPOCH,
      },
    },
  };

  struct TestDirectory(PathBuf);

  impl TestDirectory {
    fn new() -> Self {
      let timestamp = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .expect("system time should be after the Unix epoch")
        .as_nanos();
      let path = std::env::temp_dir().join(format!("vault-test-{}-{timestamp}", std::process::id()));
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

    let entry = read_entry(&location, "public/note.md").expect("entry should read");
    assert_eq!(entry.title, "Note");
    assert_ne!(entry.revision.as_str(), "");
    // Absent visibility parses as private (§2.1).
    assert_eq!(entry.visibility, api::Visibility::Private);
  }

  #[test]
  fn reading_a_missing_entry_reports_not_found() {
    let repo = TestDirectory::new();
    make_repo(&repo.0);
    write_note(&repo.0.join("public/note.md"));
    let location = VaultLocation::resolve_at(&repo.0).expect("vault should resolve");
    assert!(matches!(
      read_entry(&location, "public/missing.md"),
      Err(Error::EntryNotFound)
    ));
  }

  #[test]
  fn save_keeps_typed_filesystem_failure_and_conflict_separate() {
    let repo = TestDirectory::new();
    make_repo(&repo.0);
    write_note(&repo.0.join("public/note.md"));
    let location = VaultLocation::resolve_at(&repo.0).unwrap();
    let missing = save_entry(&location, "public/missing.md", "revision", "body", None).unwrap_err();
    assert!(
      matches!(&missing, super::SaveError::Operation(source) if matches!(source, super::Error::EntryFilesystem { .. }))
    );
    let conflict = save_entry(&location, "public/note.md", "wrong-revision", "body", None).unwrap_err();
    assert!(matches!(conflict, super::SaveError::Conflict { .. }));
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
      super::Error::File { source, .. } => source,
      other => panic!("unexpected resolution error: {other}"),
    };
    assert_eq!(source.kind(), std::io::ErrorKind::NotFound);
  }

  #[test]
  fn stale_save_without_base_is_a_strict_conflict_carrying_both_sides() {
    let repo = TestDirectory::new();
    make_repo(&repo.0);
    let path = repo.0.join("public/note.md");
    write_note(&path);
    let location = VaultLocation::resolve_at(&repo.0).unwrap();

    let error = save_entry(&location, "public/note.md", "stale", "submitted", None).unwrap_err();
    let super::SaveError::Conflict {
      current,
      current_revision,
      submitted,
    } = error
    else {
      panic!("expected a conflict");
    };
    assert!(current.contains("# Body"));
    assert_eq!(submitted, "submitted");
    assert_ne!(current_revision, "");
  }

  #[test]
  fn diverged_save_with_base_auto_merges_non_overlapping_edits() {
    let repo = TestDirectory::new();
    make_repo(&repo.0);
    let path = repo.0.join("public/note.md");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    let original = "---\ntitle: Note\n---\nline one\nline two\nline three\n";
    fs::write(&path, original).unwrap();
    let location = VaultLocation::resolve_at(&repo.0).unwrap();

    // The editor loaded `original`'s body; someone else changed line one.
    let current_body = "line one changed\nline two\nline three";
    fs::write(&path, format!("---\ntitle: Note\n---\n{current_body}\n")).unwrap();
    let mine = "line one\nline two\nline three\nline four\n";

    let outcome = save_entry(&location, "public/note.md", "stale-revision", mine, Some(original)).expect("merge");
    assert!(outcome.merged);
    assert!(outcome.entry.content.contains("line one changed"));
    assert!(outcome.entry.content.contains("line four"));
    let stored = fs::read_to_string(&path).unwrap();
    assert!(stored.contains("line one changed"));
    assert!(stored.contains("line four"));
    assert!(stored.contains("title: Note"));
  }

  #[test]
  fn diverged_save_with_overlapping_edits_conflicts_without_dropping_text() {
    let repo = TestDirectory::new();
    make_repo(&repo.0);
    let path = repo.0.join("public/note.md");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "---\ntitle: Note\n---\nshared line\n").unwrap();
    let location = VaultLocation::resolve_at(&repo.0).unwrap();
    let base = "---\ntitle: Note\n---\nshared line\n";

    fs::write(&path, "---\ntitle: Note\n---\ncurrent version\n").unwrap();

    let error = save_entry(&location, "public/note.md", "stale", "mine version", Some(base)).unwrap_err();
    let super::SaveError::Conflict { current, submitted, .. } = error else {
      panic!("expected a conflict");
    };
    assert!(current.contains("current version"));
    assert_eq!(submitted, "mine version");
    // Nothing was written.
    let stored = fs::read_to_string(&path).unwrap();
    assert!(stored.contains("current version"));
  }

  #[test]
  fn delete_removes_the_entry_and_reports_missing_entries() {
    let repo = TestDirectory::new();
    make_repo(&repo.0);
    let path = repo.0.join("public/note.md");
    write_note(&path);
    let location = VaultLocation::resolve_at(&repo.0).unwrap();

    delete_entry(&location, "public/note.md").expect("delete should succeed");
    assert!(!path.exists());

    let error = delete_entry(&location, "public/note.md").expect_err("second delete");
    assert!(matches!(error, super::Error::EntryNotFound));
  }

  #[test]
  fn edit_returns_the_body_and_revision_to_save_against() {
    let repo = TestDirectory::new();
    make_repo(&repo.0);
    let path = repo.0.join("public/note.md");
    write_note(&path);
    let location = VaultLocation::resolve_at(&repo.0).unwrap();

    let draft = edit_entry(&location, "public/note.md".into()).expect("edit");
    assert_eq!(draft.title, "Note");
    assert_eq!(draft.body, "# Body\n");
    assert!(draft.revision.is_some());

    // Round-trip: save the same body against the draft's revision.
    let revision = draft.revision.expect("revision");
    let outcome = save_entry(&location, "public/note.md", revision.as_str(), &draft.body, None).expect("save");
    assert!(!outcome.merged);
    assert_eq!(outcome.entry.revision, Revision::new(revision.as_str()));
  }

  #[test]
  fn diff3_round_trip_through_save_matches_the_merge_module() {
    // The save path uses diff3::merge on normalized bodies; guard the
    // integration point against drift.
    let merged = diff3::merge("a\nb\nc", "a\nb2\nc", "a\nb\nc3").expect("merge");
    assert_eq!(merged, "a\nb2\nc3");
  }

  fn contract_note(id: &str, visibility: &str) -> String {
    format!(
      "---\nid: {id}\ntype: fact\ntitle: Test Note\ncreated: 2026-12-15\nmodified: 2026-12-15\nauthor: manual\nsource_tool: manual\nvisibility: {visibility}\nlifecycle: active\ntags: []\n---\n\n# Test Note\n\nBody text.\n"
    )
  }

  #[test]
  fn create_entry_writes_a_contract_valid_note() {
    let repo = TestDirectory::new();
    make_repo(&repo.0);
    let location = VaultLocation::resolve_at(&repo.0).unwrap();
    let content = contract_note("fact-created-note", "private");

    let outcome = create_entry(&location, "created-note.md", &content, api::Visibility::Private).expect("create");
    assert!(!outcome.merged);
    assert_ne!(outcome.entry.revision.as_str(), "");
    assert_eq!(outcome.entry.visibility, api::Visibility::Private);
    let stored = fs::read_to_string(repo.0.join("created-note.md")).expect("file should exist");
    assert_eq!(stored, content);

    // What the store writes is what the validator accepts.
    let report = crate::validate::validate(&location.dir).expect("validate should run");
    assert!(
      report.passed(),
      "created entry should validate: {:?}",
      report.violations
    );
  }

  #[test]
  fn create_entry_refuses_an_existing_target() {
    let repo = TestDirectory::new();
    make_repo(&repo.0);
    let path = repo.0.join("existing.md");
    fs::write(&path, contract_note("fact-existing-note", "private")).unwrap();
    let location = VaultLocation::resolve_at(&repo.0).unwrap();
    let content = contract_note("fact-existing-note", "private");

    let error = create_entry(&location, "existing.md", &content, api::Visibility::Private).unwrap_err();
    let super::SaveError::Conflict {
      current,
      current_revision,
      submitted,
    } = error
    else {
      panic!("expected a conflict");
    };
    assert!(current.contains("fact-existing-note"));
    assert_ne!(current_revision, "");
    assert_eq!(submitted, content);
    assert_eq!(fs::read_to_string(&path).unwrap(), content);
  }

  #[test]
  fn create_entry_requires_the_contract_fields() {
    let repo = TestDirectory::new();
    make_repo(&repo.0);
    let location = VaultLocation::resolve_at(&repo.0).unwrap();
    let content = contract_note("fact-missing-field", "private").replace("tags: []\n", "");

    let error = create_entry(&location, "missing-field.md", &content, api::Visibility::Private).unwrap_err();
    assert!(
      matches!(&error, super::SaveError::Operation(Error::EntryMissingFields(missing)) if missing.contains("tags")),
      "expected a missing-field error, got {error:?}"
    );
    assert!(!repo.0.join("missing-field.md").exists());
  }

  #[test]
  fn create_entry_rejects_a_visibility_the_gate_did_not_authorize() {
    let repo = TestDirectory::new();
    make_repo(&repo.0);
    let location = VaultLocation::resolve_at(&repo.0).unwrap();
    let content = contract_note("fact-gated-note", "private");

    let error = create_entry(&location, "gated-note.md", &content, api::Visibility::Public).unwrap_err();
    assert!(
      matches!(
        &error,
        super::SaveError::Operation(Error::EntryVisibilityMismatch {
          found,
          expected
        }) if found == "private" && expected == "public"
      ),
      "expected a visibility mismatch, got {error:?}"
    );
    assert!(!repo.0.join("gated-note.md").exists());
  }

  #[test]
  fn set_visibility_rewrites_the_flag_under_compare_and_swap() {
    let repo = TestDirectory::new();
    make_repo(&repo.0);
    let location = VaultLocation::resolve_at(&repo.0).unwrap();
    let content = contract_note("fact-vis-note", "private");
    let outcome = create_entry(&location, "vis-note.md", &content, api::Visibility::Private).expect("create");

    let entry = set_visibility(
      &location,
      "vis-note.md",
      api::Visibility::Public,
      outcome.entry.revision.as_str(),
    )
    .expect("promote");
    assert_eq!(entry.visibility, api::Visibility::Public);
    let stored = fs::read_to_string(repo.0.join("vis-note.md")).unwrap();
    assert!(
      stored.contains("visibility: public"),
      "flag should be rewritten: {stored}"
    );
    assert!(
      stored.contains("id: fact-vis-note"),
      "the rest of the header stays untouched"
    );
    assert!(stored.contains("# Test Note"), "the body stays untouched");

    let error = set_visibility(&location, "vis-note.md", api::Visibility::Private, "stale").unwrap_err();
    assert!(
      matches!(error, super::SaveError::Conflict { .. }),
      "expected a revision conflict, got {error:?}"
    );
    assert!(
      fs::read_to_string(repo.0.join("vis-note.md"))
        .unwrap()
        .contains("visibility: public"),
      "a rejected change leaves the file alone"
    );
  }

  #[test]
  fn set_visibility_needs_an_entry_and_a_fence() {
    let repo = TestDirectory::new();
    make_repo(&repo.0);
    let location = VaultLocation::resolve_at(&repo.0).unwrap();

    let error = set_visibility(&location, "absent.md", api::Visibility::Public, "any").unwrap_err();
    assert!(
      matches!(&error, super::SaveError::Operation(Error::EntryNotFound)),
      "expected not-found, got {error:?}"
    );

    let bare = "no frontmatter here\n";
    fs::write(repo.0.join("bare.md"), bare).unwrap();
    let error = set_visibility(&location, "bare.md", api::Visibility::Public, &super::revision(bare)).unwrap_err();
    assert!(
      matches!(&error, super::SaveError::Operation(Error::EntryFrontmatter(_))),
      "expected a frontmatter error, got {error:?}"
    );
  }
}
