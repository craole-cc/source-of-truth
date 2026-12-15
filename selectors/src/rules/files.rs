//! Bounded filesystem access for a selected vault.

use crate::__internal::prelude::*;

const MAX_ENTRIES: usize = 2_048;

fn access(path: &Path, source: std::io::Error) -> Error {
  Error::Filesystem {
    operation: "read",
    path: path.to_owned(),
    source,
  }
}

fn metadata(path: &Path) -> Result<Option<fs::Metadata>> {
  match fs::symlink_metadata(path) {
    Ok(metadata) => Ok(Some(metadata)),
    Err(error) if error.kind() == std::io::ErrorKind::NotFound => Ok(None),
    Err(error) => Err(access(path, error)),
  }
}

pub fn rule_paths(vault: &Path, public_only: bool) -> Result<Vec<PathBuf>> {
  let root = metadata(vault)?.ok_or(Error::Context("vault root does not exist"))?;
  if root.file_type().is_symlink() || !root.is_dir() {
    return Err(Error::Context(
      "vault root must be a directory and must not be a symlink",
    ));
  }
  let mut pending = Vec::new();
  for visibility in if public_only {
    &["public"][..]
  } else {
    &["public", "internal", "private"][..]
  } {
    let parent = vault.join(visibility);
    if metadata(&parent)?.is_some_and(|m| m.file_type().is_symlink()) {
      return Err(super::fields::rule_error(&parent, "symlinked vault directory"));
    }
    let base = parent.join("rules");
    if let Some(metadata) = metadata(&base)? {
      if metadata.file_type().is_symlink() {
        return Err(super::fields::rule_error(&base, "rules directory is a symlink"));
      }
      if metadata.is_dir() {
        pending.push(base);
      }
    }
  }
  let mut paths = Vec::new();
  let mut visited = 0;
  while let Some(directory) = pending.pop() {
    for entry in fs::read_dir(&directory).map_err(|error| access(&directory, error))? {
      let entry = entry.map_err(|error| access(&directory, error))?;
      let path = entry.path();
      visited += 1;
      if visited > MAX_ENTRIES {
        return Err(super::fields::rule_error(
          vault,
          "rules tree exceeds the 2048-entry scan limit",
        ));
      }
      let metadata = fs::symlink_metadata(&path).map_err(|error| access(&path, error))?;
      if metadata.file_type().is_symlink() {
        return Err(super::fields::rule_error(&path, "symlinked vault entry"));
      }
      if metadata.is_dir() {
        pending.push(path);
      } else if metadata.is_file() && path.extension().is_some_and(|extension| extension == "md") {
        paths.push(path);
      }
    }
  }
  paths.sort();
  Ok(paths)
}

pub fn read_bounded(path: &Path, limit: usize) -> Result<Vec<u8>> {
  let metadata = metadata(path)?.ok_or_else(|| Error::Context("input file does not exist"))?;
  if metadata.file_type().is_symlink() || !metadata.is_file() {
    return Err(super::fields::rule_error(
      path,
      "input must be a regular non-symlink file",
    ));
  }
  let file = File::open(path).map_err(|error| access(path, error))?;
  let mut bytes = Vec::new();
  file
    .take(limit as u64)
    .read_to_end(&mut bytes)
    .map_err(|error| access(path, error))?;
  Ok(bytes)
}

pub fn project_map(path: &Path) -> Result<BTreeMap<String, String>> {
  let bytes = read_bounded(path, 1_048_577)?;
  if bytes.len() > 1_048_576 {
    return Err(Error::Context("project map exceeds the 1 MiB limit"));
  }
  let map: BTreeMap<String, String> = serde_json::from_slice(&bytes).map_err(|source| Error::Map {
    path: path.to_owned(),
    source,
  })?;
  if map
    .iter()
    .any(|(id, slug)| !super::fields::valid_id(id) || !super::fields::valid_slug(slug))
  {
    return Err(Error::Context(
      "project map must map rule IDs to lowercase project slugs",
    ));
  }
  Ok(map)
}
