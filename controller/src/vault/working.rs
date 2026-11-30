//! Read and edit the local Markdown files behind search results.

use {
  super::{
    MAX_ENTRY_BYTES,
    snapshot::validate_vault_path,
  },
  crate::__internal::prelude::*,
};

pub(super) fn read_entry(root: &Path, path: &str) -> StdResult<VaultEntry, String> {
  let (directory, name) = open_parent(root, path)?;
  let (content, _) = read_file(&directory, name)?;
  Ok(entry(path, content))
}

pub(super) fn edit_entry(root: &Path, path: String) -> StdResult<VaultDraft, String> {
  let (directory, name) = open_parent(root, &path)?;
  let (content, _) = read_file(&directory, name)?;
  let (header, body) = split_markdown(&content);
  Ok(VaultDraft {
    title: title(header, body, &path),
    path,
    body: body.to_owned(),
    revision: revision(&content),
  })
}

pub(super) fn save_entry(root: &Path, path: &str, expected: &str, body: &str) -> StdResult<VaultEntry, VaultSaveError> {
  let (directory, name) = open_parent(root, path).map_err(VaultSaveError::Failure)?;
  let (current, mode) = read_file(&directory, name).map_err(VaultSaveError::Failure)?;
  if revision(&current) != expected {
    return Err(VaultSaveError::Conflict);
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
    return Err(VaultSaveError::Failure(
      "The Markdown body is too large or contains a NUL byte.".into(),
    ));
  }
  replace_file(&directory, name, &current, &content, mode)?;
  Ok(entry(path, content))
}

fn open_parent<'a>(root: &Path, path: &'a str) -> StdResult<(File, &'a str), String> {
  validate_vault_path(path)?;
  if path.split('/').any(|part| part.is_empty() || part.starts_with('.')) {
    return Err("The path must identify a visible Markdown entry in the vault.".into());
  }
  let (parent, name) = path.rsplit_once('/').unwrap_or(("", path));
  let checkout = File::open(root).map_err(|error| format!("Could not open the checkout: {error}"))?;
  let directory = openat2(
    &checkout,
    Path::new("library").join(parent),
    OFlags::RDONLY | OFlags::DIRECTORY | OFlags::CLOEXEC,
    Mode::empty(),
    ResolveFlags::BENEATH | ResolveFlags::NO_SYMLINKS,
  )
  .map_err(|error| format!("Could not open the entry's vault directory: {error}"))?;
  Ok((File::from(directory), name))
}

fn read_file(directory: &File, name: &str) -> StdResult<(String, u32), String> {
  let file = openat(
    directory,
    name,
    OFlags::RDONLY | OFlags::NOFOLLOW | OFlags::NONBLOCK | OFlags::CLOEXEC,
    Mode::empty(),
  )
  .map(File::from)
  .map_err(|error| format!("Could not open the Markdown entry: {error}"))?;
  let metadata = file
    .metadata()
    .map_err(|error| format!("Could not inspect the Markdown entry: {error}"))?;
  if !metadata.is_file() || metadata.len() > MAX_ENTRY_BYTES as u64 {
    return Err("The entry must be a regular Markdown file within the display size limit.".into());
  }
  let mut content = String::new();
  file
    .take((MAX_ENTRY_BYTES + 1) as u64)
    .read_to_string(&mut content)
    .map_err(|error| format!("Could not read the Markdown entry: {error}"))?;
  if content.len() > MAX_ENTRY_BYTES {
    return Err("The entry exceeds the display size limit.".into());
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
  getrandom(&mut random).map_err(|error| VaultSaveError::Failure(format!("Could not prepare a save: {error}")))?;
  let temporary = format!(".sot-edit-{:032x}.tmp", u128::from_ne_bytes(random));
  let mut file = openat(
    directory,
    temporary.as_str(),
    OFlags::RDWR | OFlags::CREATE | OFlags::EXCL | OFlags::CLOEXEC,
    Mode::RUSR | Mode::WUSR,
  )
  .map(File::from)
  .map_err(|error| VaultSaveError::Failure(format!("Could not create the replacement: {error}")))?;
  let outcome = (|| {
    file
      .write_all(content.as_bytes())
      .and_then(|()| file.set_permissions(Permissions::from_mode(mode & 0o777)))
      .and_then(|()| file.sync_all())
      .map_err(|error| VaultSaveError::Failure(format!("Could not write the replacement: {error}")))?;
    if !read_file(directory, name).is_ok_and(|(current, _)| current == expected) {
      return Err(VaultSaveError::Conflict);
    }
    renameat_with(directory, temporary.as_str(), directory, name, RenameFlags::EXCHANGE)
      .map_err(|error| VaultSaveError::Failure(format!("Could not save the Markdown entry: {error}")))
  })();
  if let Err(error) = outcome {
    let _ = unlinkat(directory, temporary.as_str(), AtFlags::empty());
    return Err(error);
  }
  if read_file(directory, &temporary).is_ok_and(|(previous, _)| previous == expected) {
    let _ = unlinkat(directory, temporary.as_str(), AtFlags::empty());
    return Ok(());
  }

  // The exchange keeps the exact file displaced by the save, even if a writer
  // changed it after the revision check. Restore it if the replacement is ours.
  if read_file(directory, name).is_ok_and(|(installed, _)| installed == content)
    && renameat_with(directory, temporary.as_str(), directory, name, RenameFlags::EXCHANGE).is_ok()
    && read_file(directory, &temporary).is_ok_and(|(replacement, _)| replacement == content)
  {
    let _ = unlinkat(directory, temporary.as_str(), AtFlags::empty());
    return Err(VaultSaveError::Conflict);
  }
  Err(VaultSaveError::Failure(format!(
    "Another writer changed this entry during the save. A recovery file was kept beside it at {temporary}."
  )))
}

pub(super) fn overlay_paths(root: &Path, commit: Option<&str>) -> StdResult<HashSet<String>, String> {
  let mut paths = if let Some(commit) = commit {
    git_paths(
      root,
      &[
        "diff",
        "--no-ext-diff",
        "--no-renames",
        "--name-only",
        "-z",
        commit,
        "--",
        "library",
      ],
    )?
  } else {
    git_paths(root, &["ls-files", "--cached", "-z", "--", "library"])?
  };
  paths.extend(git_paths(
    root,
    &["ls-files", "--others", "--exclude-standard", "-z", "--", "library"],
  )?);
  Ok(paths)
}

fn git_paths(root: &Path, arguments: &[&str]) -> StdResult<HashSet<String>, String> {
  let output = Command::new("git")
    .args(arguments)
    .current_dir(root)
    .output()
    .map_err(|error| format!("Could not list working vault files: {error}"))?;
  if !output.status.success() {
    return Err("Git could not list working vault files.".into());
  }
  Ok(
    output
      .stdout
      .split(|byte| *byte == 0)
      .filter_map(|path| {
        let path = str::from_utf8(path).ok()?.strip_prefix("library/")?;
        validate_vault_path(path).ok()?;
        Some(path.to_owned())
      })
      .collect(),
  )
}

pub(super) fn search_paths(root: &Path, paths: &HashSet<String>, query: &str) -> Vec<VaultSearchResult> {
  let query = query.trim().to_lowercase();
  let mut matches = paths
    .iter()
    .filter_map(|path| {
      let note = read_entry(root, path).ok()?;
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
