//! Flag-based selection of the public projection (architecture.md §2.3).
//!
//! One definition of public: an entry's `visibility` flag, never its path.
//! Markdown files select by flag; non-markdown files (assets, sidecars)
//! publish when their nearest directory-with-markdown subtree contains only
//! public-flagged markdown, so bundles keep their resources without letting
//! a mixed directory leak.

use {
  crate::frontmatter,
  std::{
    collections::BTreeMap,
    path::Path,
    process::Command,
  },
};

/// Maximum number of files a projection may select.
pub const MAX_SELECTED_FILES: usize = 10_000;
/// Maximum combined path bytes a projection may select.
pub const MAX_PATH_BYTES: usize = 256 * 1024;

/// Projection selection failures.
#[derive(Debug, miette::Diagnostic, thiserror::Error)]
pub enum Error {
  /// The revision is not a full object ID.
  #[error("revision must be a full Git object ID")]
  #[diagnostic(
    code(content::projection::revision),
    help("Pass the full commit object ID pinned for the mirror.")
  )]
  Revision,
  /// The vault prefix escapes the repository or is absolute.
  #[error("vault prefix must be a repository-relative path without `..` components")]
  #[diagnostic(
    code(content::projection::vault_prefix),
    help("Pass the vault path relative to the repository root.")
  )]
  VaultPrefix,
  /// A Git subprocess failed.
  #[error("git: {0}")]
  #[diagnostic(
    code(content::projection::git),
    help("Check the repository state and Git installation.")
  )]
  Git(String),
  /// An entry's frontmatter failed the contract.
  #[error("{path}: {source}")]
  #[diagnostic(code(content::projection::frontmatter))]
  Entry {
    /// Path of the offending entry.
    path: String,
    /// The frontmatter failure.
    #[source]
    source: frontmatter::Error,
  },
  /// A public entry lacks id or type.
  #[error("{path}: public entry must declare id and type")]
  #[diagnostic(code(content::projection::identity), help("Add id and type fields to the entry."))]
  Identity {
    /// Path of the offending entry.
    path: String,
  },
  /// The pinned commit contains a tracked symlink.
  #[error("tracked symlinks exist in the committed public/ tree; refusing to create mirror")]
  #[diagnostic(code(content::projection::symlink), help("Replace the symlink with a regular file."))]
  Symlink,
  /// The pinned commit contains a tracked gitlink.
  #[error("tracked gitlinks exist in the committed public/ tree; refusing to create mirror")]
  #[diagnostic(code(content::projection::gitlink), help("Remove the gitlink from the vault."))]
  Gitlink,
  /// The selection exceeds the file count limit.
  #[error("public selection exceeds {MAX_SELECTED_FILES} files")]
  #[diagnostic(
    code(content::projection::file_limit),
    help("Split the projection or remove entries.")
  )]
  FileLimit,
  /// The selection exceeds the path byte limit.
  #[error("public selection paths exceed {MAX_PATH_BYTES} bytes")]
  #[diagnostic(
    code(content::projection::path_limit),
    help("Shorten paths or split the projection.")
  )]
  PathLimit,
}

/// Select the public projection's file paths at a pinned revision.
///
/// Returns sorted repository-relative paths: every Markdown file whose
/// `visibility` flag is `public`, plus non-Markdown files whose nearest
/// directory-with-markdown subtree is all-public.
///
/// # Errors
///
/// Returns an [`Error`] when the revision or prefix is malformed, Git fails,
/// any Markdown entry breaks the frontmatter contract (including an unknown
/// visibility value anywhere in the vault), a public entry lacks identity
/// fields, the pinned commit tracks symlinks or gitlinks among candidates,
/// or the selection exceeds its limits.
pub fn public_paths(git: &Path, repository: &Path, revision: &str, vault_prefix: &str) -> Result<Vec<String>, Error> {
  validate_revision(revision)?;
  let prefix = normalize_prefix(vault_prefix)?;
  let entries = tree_entries(git, repository, revision, &prefix)?;
  let mut markdown: Vec<(String, bool)> = Vec::new();
  let mut assets: Vec<String> = Vec::new();
  for (mode, path) in entries {
    match mode.as_str() {
      "120000" => return Err(Error::Symlink),
      "160000" => return Err(Error::Gitlink),
      _ => {}
    }
    if is_markdown(&path) {
      let entry = frontmatter::parse(&blob(git, repository, revision, &path)?).map_err(|source| Error::Entry {
        path: path.clone(),
        source,
      })?;
      let public = match entry.visibility {
        api::Visibility::Public => {
          if entry.id.is_none() || entry.entry_type.is_none() {
            return Err(Error::Identity { path });
          }
          true
        }
        _ => false,
      };
      markdown.push((path, public));
    } else {
      assets.push(path);
    }
  }
  let mut directories: BTreeMap<String, bool> = BTreeMap::new();
  for (path, public) in &markdown {
    let mut directory = parent_directory(path);
    loop {
      let all_public = directories.entry(directory.clone()).or_insert(true);
      *all_public &= *public;
      if directory.is_empty() || directory == prefix {
        break;
      }
      directory = parent_directory(&directory);
    }
  }
  let mut selected: Vec<String> = Vec::new();
  for path in assets {
    let mut directory = parent_directory(&path);
    loop {
      if let Some(all_public) = directories.get(&directory) {
        if *all_public {
          selected.push(path);
        }
        break;
      }
      if directory.is_empty() || directory == prefix {
        break;
      }
      directory = parent_directory(&directory);
    }
  }
  selected.extend(markdown.into_iter().filter(|(_, public)| *public).map(|(path, _)| path));
  selected.sort_unstable();
  selected.dedup();
  let bytes: usize = selected.iter().map(|path| path.len() + 1).sum();
  if selected.len() > MAX_SELECTED_FILES {
    return Err(Error::FileLimit);
  }
  if bytes > MAX_PATH_BYTES {
    return Err(Error::PathLimit);
  }
  Ok(selected)
}

fn validate_revision(revision: &str) -> Result<(), Error> {
  let valid_length = revision.len() == 40 || revision.len() == 64;
  if !valid_length
    || !revision
      .bytes()
      .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
  {
    return Err(Error::Revision);
  }
  Ok(())
}

fn normalize_prefix(vault_prefix: &str) -> Result<String, Error> {
  let trimmed = vault_prefix.trim_matches('/');
  if trimmed.is_empty() || trimmed == "." {
    return Ok(String::new());
  }
  if trimmed.starts_with('/') || trimmed.split('/').any(|part| part == ".." || part.is_empty()) {
    return Err(Error::VaultPrefix);
  }
  Ok(trimmed.to_owned())
}

fn is_markdown(path: &str) -> bool {
  path
    .rsplit_once('.')
    .is_some_and(|(_, extension)| extension.eq_ignore_ascii_case("md") || extension.eq_ignore_ascii_case("markdown"))
}

fn parent_directory(path: &str) -> String {
  path
    .rfind('/')
    .map_or_else(String::new, |index| path[..index].to_owned())
}

fn git_environment(command: &mut Command) {
  for name in [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_INDEX_FILE",
    "GIT_COMMON_DIR",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
    "GIT_PREFIX",
  ] {
    command.env_remove(name);
  }
  command
    .env("GIT_NO_REPLACE_OBJECTS", "1")
    .env("GIT_TERMINAL_PROMPT", "0")
    .env("GIT_NO_LAZY_FETCH", "1")
    .env("GIT_ALLOW_PROTOCOL", "");
}

fn run(git: &Path, repository: &Path, arguments: &[&str]) -> Result<Vec<u8>, Error> {
  let mut command = Command::new(git);
  git_environment(&mut command);
  command.arg("-C").arg(repository).args(arguments);
  let output = command.output().map_err(|source| Error::Git(source.to_string()))?;
  if !output.status.success() {
    let detail = String::from_utf8_lossy(&output.stderr);
    return Err(Error::Git(detail.trim().to_owned()));
  }
  Ok(output.stdout)
}

fn tree_entries(git: &Path, repository: &Path, revision: &str, prefix: &str) -> Result<Vec<(String, String)>, Error> {
  let mut arguments = vec!["ls-tree", "-r", "-z", revision];
  if !prefix.is_empty() {
    arguments.push("--");
    arguments.push(prefix);
  }
  let stdout = run(git, repository, &arguments)?;
  let mut entries = Vec::new();
  for record in stdout.split(|byte| *byte == 0) {
    if record.is_empty() {
      continue;
    }
    let record = std::str::from_utf8(record).map_err(|_| Error::Git("ls-tree returned non-UTF-8".to_owned()))?;
    let (header, path) = record
      .split_once('\t')
      .ok_or_else(|| Error::Git("malformed ls-tree record".to_owned()))?;
    let mode = header.split(' ').next().unwrap_or_default().to_owned();
    entries.push((mode, path.to_owned()));
  }
  Ok(entries)
}

fn blob(git: &Path, repository: &Path, revision: &str, path: &str) -> Result<String, Error> {
  let object = format!("{revision}:{path}");
  let stdout = run(git, repository, &["cat-file", "blob", &object])?;
  String::from_utf8(stdout).map_err(|_| Error::Git("entry is not UTF-8".to_owned()))
}
