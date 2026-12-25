//! Flag-based selection of the public projection (architecture.md §2.3).
//!
//! One definition of public: an entry's `visibility` flag, never its path.
//! Markdown files select by flag; non-markdown files (assets, sidecars)
//! publish when their nearest directory-with-markdown subtree contains only
//! public-flagged markdown, so bundles keep their resources without letting
//! a mixed directory leak. A bundle's `SKILL.md` carries its flag inside the
//! `metadata.sot` JSON record (the Agent Skills frontmatter subset forbids a
//! top-level `visibility`); such a record grants its visibility only from
//! the documented `<visibility>/skills/<name>/SKILL.md` placement, and a
//! misplaced record fails the selection closed.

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
  /// A bundle record's visibility does not match its placement.
  #[error("{path}: metadata.sot type or visibility does not match bundle placement")]
  #[diagnostic(
    code(content::projection::bundle_placement),
    help("Place bundle records at <visibility>/skills/<name>/SKILL.md with a matching visibility.")
  )]
  BundlePlacement {
    /// Path of the offending entry.
    path: String,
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
  Ok(
    select_entries(git, repository, revision, vault_prefix, "public")?
      .into_iter()
      .map(|(_, path)| path)
      .collect(),
  )
}

/// The staged selection without touching the filesystem: repository paths
/// paired with their layout-relative destinations (§2.3).
///
/// # Errors
///
/// Fails when the revision, vault prefix, or area is invalid, when Git
/// cannot list the pinned tree, or when any selected entry breaks the
/// publication contract (flags, identity, symlinks, archive attributes,
/// or the selection limits).
pub fn select(
  git: &Path,
  repository: &Path,
  revision: &str,
  vault_prefix: &str,
  public_area: &str,
) -> Result<Vec<Staged>, Error> {
  let area = normalize_area(public_area)?;
  let prefix = normalize_prefix(vault_prefix)?;
  let entries = select_entries(git, repository, revision, &prefix, &area)?;
  Ok(
    entries
      .into_iter()
      .map(|(_mode, path)| {
        let staged_path = staged_path(&path, &prefix, &area);
        Staged {
          repository_path: path,
          staged_path,
        }
      })
      .collect(),
  )
}

/// One selected file: its repository path and where it lands in the
/// staged projection (`public/` + vault-relative, with the public area
/// directory stripped so conformant layouts stay unchanged).
#[derive(Debug)]
pub struct Staged {
  /// Repository-relative path of the selected file at the pinned revision.
  pub repository_path: String,
  /// Path of the file inside the staged `public/` tree.
  pub staged_path: String,
}

/// Materialize the flag-selected projection under `output/public/`.
///
/// Writes each selected blob with its committed executable bit; symlinks
/// and gitlinks never reach this point because selection rejects them.
///
/// # Errors
///
/// Returns the same selection [`Error`]s as [`public_paths`], plus Git or
/// filesystem failures while writing, an invalid `public_area`, or a
/// non-UTF-8 entry.
pub fn materialize(
  git: &Path,
  repository: &Path,
  revision: &str,
  vault_prefix: &str,
  public_area: &str,
  output: &Path,
) -> Result<Vec<Staged>, Error> {
  let prefix = normalize_prefix(vault_prefix)?;
  let area = normalize_area(public_area)?;
  let entries = select_entries(git, repository, revision, &prefix, &area)?;
  let mut staged = Vec::with_capacity(entries.len());
  for (mode, path) in entries {
    let relative = staged_path(&path, &prefix, &area);
    let destination = output.join("public").join(&relative);
    if let Some(parent) = destination.parent() {
      std::fs::create_dir_all(parent).map_err(|source| Error::Git(source.to_string()))?;
    }
    let bytes = blob_bytes(git, repository, revision, &path)?;
    std::fs::write(&destination, bytes).map_err(|source| Error::Git(source.to_string()))?;
    if mode == "100755" {
      use std::os::unix::fs::PermissionsExt;
      std::fs::set_permissions(&destination, std::fs::Permissions::from_mode(0o755))
        .map_err(|source| Error::Git(source.to_string()))?;
    }
    staged.push(Staged {
      repository_path: path,
      staged_path: relative,
    });
  }
  Ok(staged)
}

fn staged_path(path: &str, prefix: &str, area: &str) -> String {
  let rest = if prefix.is_empty() {
    path
  } else {
    path
      .strip_prefix(prefix)
      .and_then(|rest| rest.strip_prefix('/'))
      .unwrap_or(path)
  };
  rest
    .strip_prefix(area)
    .and_then(|rest| rest.strip_prefix('/'))
    .unwrap_or(rest)
    .to_owned()
}

fn normalize_area(public_area: &str) -> Result<String, Error> {
  if public_area.is_empty() || public_area == "." || public_area == ".." || public_area.contains('/') {
    return Err(Error::VaultPrefix);
  }
  Ok(public_area.to_owned())
}

fn select_entries(
  git: &Path,
  repository: &Path,
  revision: &str,
  vault_prefix: &str,
  public_area: &str,
) -> Result<Vec<(String, String)>, Error> {
  validate_revision(revision)?;
  let prefix = normalize_prefix(vault_prefix)?;
  let entries = tree_entries(git, repository, revision, &prefix)?;
  let mut markdown: Vec<(String, bool)> = Vec::new();
  let mut assets: Vec<(String, String)> = Vec::new();
  let mut special: Vec<(String, String)> = Vec::new();
  for (mode, path) in entries {
    match mode.as_str() {
      // Symlinks and gitlinks cannot carry frontmatter, so their publication
      // flag is unknowable; they are rejected only when their directory chain
      // is public, after the Markdown flags are known (§2.3).
      "120000" | "160000" => {
        special.push((mode, path));
        continue;
      }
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
          // A bundle record publishes only from its documented placement:
          // the record's visibility must agree with the area directory, and
          // the file must be exactly <area>/skills/<name>/SKILL.md. The
          // grant itself still comes from the entry's visibility flag; the
          // placement check only fails closed where they disagree.
          if entry.from_bundle_record && !bundle_placement_matches(&path, vault_prefix, public_area) {
            return Err(Error::BundlePlacement { path });
          }
          true
        }
        _ => false,
      };
      markdown.push((path, public));
    } else {
      assets.push((mode, path));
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
  let mut selected: Vec<(String, String)> = Vec::new();
  for (mode, path) in assets {
    let mut directory = parent_directory(&path);
    loop {
      if let Some(all_public) = directories.get(&directory) {
        if *all_public {
          selected.push((mode, path));
        }
        break;
      }
      if directory.is_empty() || directory == prefix {
        break;
      }
      directory = parent_directory(&directory);
    }
  }
  for (mode, path) in &special {
    let mut directory = parent_directory(path);
    loop {
      if let Some(all_public) = directories.get(&directory) {
        if *all_public {
          return Err(if mode == "120000" {
            Error::Symlink
          } else {
            Error::Gitlink
          });
        }
        break;
      }
      if directory.is_empty() || directory == prefix {
        break;
      }
      directory = parent_directory(&directory);
    }
  }
  selected.extend(
    markdown
      .into_iter()
      .filter(|(_, public)| *public)
      .map(|(path, _)| ("100644".to_owned(), path)),
  );
  selected.sort_unstable_by(|left, right| left.1.cmp(&right.1));
  selected.dedup();
  let bytes: usize = selected.iter().map(|(_, path)| path.len() + 1).sum();
  if selected.len() > MAX_SELECTED_FILES {
    return Err(Error::FileLimit);
  }
  if bytes > MAX_PATH_BYTES {
    return Err(Error::PathLimit);
  }
  reject_archive_attributes(git, repository, revision, &selected)?;
  Ok(selected)
}

/// Reject `export-ignore`/`export-subst` on selected paths (agent-mirror
/// parity): the projection is built from raw blobs, so an archive attribute
/// would silently drop or rewrite published content.
fn reject_archive_attributes(
  git: &Path,
  repository: &Path,
  revision: &str,
  selected: &[(String, String)],
) -> Result<(), Error> {
  const ATTRIBUTES: [&str; 2] = ["export-ignore", "export-subst"];
  for chunk in selected.chunks(500) {
    let mut arguments: Vec<&str> = vec!["check-attr", "--source", revision, "-z"];
    arguments.extend(ATTRIBUTES);
    arguments.push("--");
    let paths: Vec<&str> = chunk.iter().map(|(_, path)| path.as_str()).collect();
    arguments.extend(paths);
    let stdout = run(git, repository, &arguments)?;
    let fields: Vec<&[u8]> = stdout
      .split(|byte| *byte == 0)
      .filter(|field| !field.is_empty())
      .collect();
    if fields.len() % 3 != 0 {
      return Err(Error::Git("malformed archive attribute report".to_owned()));
    }
    for entry in fields.chunks(3) {
      let [path, _attribute, value] = entry else {
        continue;
      };
      let value = std::str::from_utf8(value).unwrap_or("");
      if value == "set" || value == "true" {
        let path = String::from_utf8_lossy(path);
        return Err(Error::Git(format!(
          "export-ignore or export-subst affects the committed public tree: {path}"
        )));
      }
    }
  }
  Ok(())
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

/// True when `path` is exactly `<prefix>/<area>/skills/<name>/SKILL.md`
/// with a single non-empty `<name>` component — the documented bundle
/// placement for the given visibility area.
fn bundle_placement_matches(path: &str, vault_prefix: &str, public_area: &str) -> bool {
  let relative = if vault_prefix.is_empty() {
    path
  } else {
    match path.strip_prefix(vault_prefix).and_then(|rest| rest.strip_prefix('/')) {
      Some(rest) => rest,
      None => return false,
    }
  };
  let Some(rest) = relative.strip_prefix(public_area).and_then(|rest| rest.strip_prefix('/')) else {
    return false;
  };
  let Some(name) = rest
    .strip_prefix("skills/")
    .and_then(|rest| rest.strip_suffix("/SKILL.md"))
  else {
    return false;
  };
  !name.is_empty() && !name.contains('/')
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
  let literal = format!(":(literal){prefix}");
  let mut arguments = vec!["ls-tree", "-r", "-z", revision];
  if !prefix.is_empty() {
    arguments.push("--");
    arguments.push(&literal);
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

fn blob_bytes(git: &Path, repository: &Path, revision: &str, path: &str) -> Result<Vec<u8>, Error> {
  let object = format!("{revision}:{path}");
  run(git, repository, &["cat-file", "blob", &object])
}

fn blob(git: &Path, repository: &Path, revision: &str, path: &str) -> Result<String, Error> {
  let bytes = blob_bytes(git, repository, revision, path)?;
  String::from_utf8(bytes).map_err(|_| Error::Git("entry is not UTF-8".to_owned()))
}

macros::export_module!(projection);
