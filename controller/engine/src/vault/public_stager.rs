//! In-process port of `build/prepare-public-generation.py` (public snapshot
//! generation stager). `prepare` stages the selected public projection into a
//! retained `source-of-truth-memory.*` generation and verifies it through
//! [`crate::vault::public_verifier`]; `extract_archive` unpacks a public
//! snapshot archive into fresh source and mirror roots.

#[allow(unused_imports)]
use crate::__internal::prelude::*;
#[cfg(test)]
use std::{
  collections::HashSet,
  ffi::OsStr,
  os::unix::ffi::OsStrExt as _,
};
use {
  crate::vault::public_verifier::verifier_main_with,
  std::{
    fs,
    path::{
      Path,
      PathBuf,
    },
  },
};

#[cfg(test)]
pub const MAX_ARCHIVE_FILE_BYTES: u64 = 256 * 1024 * 1024;
#[cfg(test)]
pub const MAX_ARCHIVE_TOTAL_BYTES: u64 = 2 * 1024 * 1024 * 1024;
#[cfg(test)]
pub const MAX_ARCHIVE_ENTRIES: usize = 100_000;

#[derive(Debug)]
pub struct PreparationError(pub String);

impl std::fmt::Display for PreparationError {
  fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    formatter.write_str(&self.0)
  }
}

pub type Result<T> = std::result::Result<T, PreparationError>;

fn perr<T>(message: impl Into<String>) -> Result<T> {
  Err(PreparationError(message.into()))
}

// ===== minimal POSIX tar reader (ustar + pax + GNU longname) =====

#[cfg(test)]
pub struct TarEntry {
  pub(crate) path: Vec<u8>,
  pub(crate) kind: u8,
  pub(crate) size: u64,
  pub(crate) data: Vec<u8>,
}

#[cfg(test)]
pub fn read_tar_entries(archive: &[u8]) -> Result<Vec<TarEntry>> {
  let mut entries = Vec::new();
  let mut offset = 0usize;
  let mut longname: Option<Vec<u8>> = None;
  let mut pax_name: Option<Vec<u8>> = None;
  while offset + 512 <= archive.len() {
    let header = &archive[offset..offset + 512];
    if header.iter().all(|byte| *byte == 0) {
      break;
    }
    let name = tar_string(&header[0..100]);
    let size = tar_octal(&header[124..136])?;
    let type_flag = header[156];
    let ustar = &header[257..262] == b"ustar";
    let prefix = if ustar {
      tar_string(&header[345..500])
    } else {
      Vec::new()
    };
    let data_start = offset + 512;
    let data_end = data_start
      .saturating_add(usize::try_from(size).unwrap_or(usize::MAX))
      .min(archive.len());
    let data = &archive[data_start..data_end];
    offset = data_start.saturating_add(
      usize::try_from(size.div_ceil(512))
        .unwrap_or(usize::MAX)
        .saturating_mul(512),
    );
    match type_flag {
      b'L' => {
        // GNU longname: the body is the next entry's path.
        longname = Some(data.split(|byte| *byte == 0).next().unwrap_or_default().to_vec());
        continue;
      }
      b'x' | b'g' => {
        // pax extended header: "LEN keyword=value\n" records.
        let mut rest = data;
        while !rest.is_empty() {
          let Some(space) = rest.iter().position(|byte| *byte == b' ') else {
            break;
          };
          let Ok(length) = std::str::from_utf8(&rest[..space]).unwrap_or_default().parse::<usize>() else {
            break;
          };
          if length == 0 || space + 1 + length > rest.len() {
            break;
          }
          let record = &rest[space + 1..space + 1 + length];
          rest = &rest[space + 1 + length..];
          let record = record.strip_suffix(b"\n").unwrap_or(record);
          if let Some(value) = record.strip_prefix(b"path=") {
            pax_name = Some(value.to_vec());
          }
        }
        continue;
      }
      b'0' | b'\0' | b'5' => {}
      _ => return perr("public archive contains a link or special file"),
    }
    let mut path = longname.take().unwrap_or_else(|| {
      pax_name.take().unwrap_or_else(|| {
        if prefix.is_empty() {
          name
        } else {
          let mut full = prefix;
          full.push(b'/');
          full.extend_from_slice(&name);
          full
        }
      })
    });
    if pax_name.is_some() && longname.is_none() {
      // consume whichever was used
    }
    if path.is_empty() {
      return perr("public archive has an invalid or duplicate path");
    }
    entries.push(TarEntry {
      path: std::mem::take(&mut path),
      kind: type_flag,
      size,
      data: data.to_vec(),
    });
  }
  Ok(entries)
}

#[cfg(test)]
fn tar_string(bytes: &[u8]) -> Vec<u8> {
  bytes.split(|byte| *byte == 0).next().unwrap_or_default().to_vec()
}

#[cfg(test)]
fn tar_octal(bytes: &[u8]) -> Result<u64> {
  let text = String::from_utf8_lossy(bytes);
  let text = text.trim_matches(|character| character == ' ' || character == '\0');
  if text.is_empty() {
    return Ok(0);
  }
  u64::from_str_radix(text, 8).map_err(|_| PreparationError("public archive contains an oversized file".to_string()))
}

// ===== archive extraction =====

#[cfg(test)]
pub fn extract_archive(archive: &[u8], source_root: &Path, mirror_root: &Path) -> Result<()> {
  let entries = read_tar_entries(archive)?;
  if entries.len() > MAX_ARCHIVE_ENTRIES {
    return perr("public archive exceeds the entry limit");
  }
  let mut seen = HashSet::new();
  let mut total: u64 = 0;
  for entry in &entries {
    let path = &entry.path;
    if !path.starts_with(b"public/") {
      return perr("public archive has an invalid or duplicate path");
    }
    let components: Vec<&[u8]> = path.split(|byte| *byte == b'/').collect();
    if components.len() > 128
      || components
        .iter()
        .any(|component| component.is_empty() || *component == b"." || *component == b"..")
    {
      return perr("public archive has an invalid or duplicate path");
    }
    if !seen.insert(path.clone()) {
      return perr("public archive has an invalid or duplicate path");
    }
    if entry.kind == b'5' {
      for root in [source_root, mirror_root] {
        fs::create_dir_all(root.join(OsStr::from_bytes(path))).map_err(|error| PreparationError(error.to_string()))?;
      }
      continue;
    }
    if entry.kind != b'0' && entry.kind != b'\0' {
      return perr("public archive contains a link or special file");
    }
    if entry.size > MAX_ARCHIVE_FILE_BYTES {
      return perr("public archive contains an oversized file");
    }
    total += entry.size;
    if total > MAX_ARCHIVE_TOTAL_BYTES {
      return perr("public archive content exceeds the byte limit");
    }
    if entry.data.is_empty() && entry.size > 0 {
      return perr("public archive file has no content");
    }
    for root in [source_root, mirror_root] {
      let target = root.join(OsStr::from_bytes(path));
      let Some(parent) = target.parent() else {
        return perr("public archive has an invalid or duplicate path");
      };
      fs::create_dir_all(parent).map_err(|error| PreparationError(error.to_string()))?;
      fs::write(&target, &entry.data).map_err(|error| PreparationError(error.to_string()))?;
    }
  }
  Ok(())
}

// ===== generation preparation =====

fn is_relative_to(path: &Path, base: &Path) -> bool {
  path.starts_with(base)
}

fn copy_tree(from: &Path, to: &Path) -> Result<()> {
  fs::create_dir_all(to).map_err(|error| PreparationError(error.to_string()))?;
  let entries = fs::read_dir(from).map_err(|error| PreparationError(error.to_string()))?;
  for entry in entries {
    let entry = entry.map_err(|error| PreparationError(error.to_string()))?;
    let target = to.join(entry.file_name());
    let file_type = entry.file_type().map_err(|error| PreparationError(error.to_string()))?;
    if file_type.is_dir() {
      copy_tree(&entry.path(), &target)?;
    } else {
      fs::copy(entry.path(), &target).map_err(|error| PreparationError(error.to_string()))?;
    }
  }
  Ok(())
}

pub struct PrepareOptions {
  pub(crate) repository: PathBuf,
  pub(crate) commit: String,
  pub(crate) vault: String,
  pub(crate) parent: PathBuf,
  pub(crate) git: PathBuf,
  pub(crate) verifier: PathBuf,
}

#[derive(Debug)]
pub struct Generation {
  pub(crate) path: PathBuf,
  pub(crate) source: PathBuf,
  pub(crate) mirror: PathBuf,
  pub(crate) manifest: PathBuf,
  pub(crate) commit: String,
}

#[allow(clippy::too_many_lines)] // scenario script; steps mirror the shell original
pub fn prepare(options: &PrepareOptions) -> Result<Generation> {
  for (name, path) in [
    ("repository", &options.repository),
    ("parent", &options.parent),
    ("git", &options.git),
    ("verifier", &options.verifier),
  ] {
    if !path.is_absolute() {
      return perr(format!("{name} must be an absolute path"));
    }
    if !path.exists() {
      return perr("repository, parent, git, or verifier has the wrong type");
    }
  }
  let repository = options
    .repository
    .canonicalize()
    .map_err(|error| PreparationError(error.to_string()))?;
  let parent = options
    .parent
    .canonicalize()
    .map_err(|error| PreparationError(error.to_string()))?;
  if is_relative_to(&parent, &repository) {
    return perr("generation parent must be separate from the repository");
  }
  if options.commit.len() != 40 && options.commit.len() != 64
    || !options
      .commit
      .bytes()
      .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
  {
    return perr("commit must be a full lowercase Git object ID");
  }
  if options.vault.is_empty()
    || options
      .vault
      .split('/')
      .any(|component| component.is_empty() || component == "." || component == ".." || component.contains(':'))
  {
    return perr("vault must be a non-empty repository-relative path");
  }
  let generation = parent.join(format!("source-of-truth-memory.{}", std::process::id()));
  let source = generation.join("library").join("source");
  let mirror = generation.join("library").join("mirror");
  let staging = generation.join("staging");
  let manifest = generation.join("snapshot.manifest");
  let create = || -> Result<()> {
    fs::create_dir_all(&source).map_err(|error| PreparationError(error.to_string()))?;
    fs::create_dir_all(&mirror).map_err(|error| PreparationError(error.to_string()))?;
    // Stage the public projection in-process through the content crate.
    fs::create_dir_all(generation.join("home")).map_err(|error| PreparationError(error.to_string()))?;
    let materialized = content::projection::materialize(
      &options.git,
      &repository,
      &options.commit,
      &options.vault,
      "public",
      &staging,
    )
    .map_err(|error| PreparationError(format!("public projection helper failed: {error}")))?;
    if materialized.is_empty() {
      return perr("selected vault has no public entries by visibility flag");
    }
    let public = staging.join("public");
    copy_tree(&public, &source.join("public"))?;
    copy_tree(&public, &mirror.join("public"))?;
    // Build the NUL-delimited pathlist and run the verifier in-process.
    let mut pathlist = Vec::new();
    for item in &materialized {
      pathlist.extend_from_slice(item.repository_path.as_bytes());
      pathlist.push(0);
      pathlist.extend_from_slice(item.staged_path.as_bytes());
      pathlist.push(0);
    }
    let scratch = generation.join("public-paths.bin");
    fs::write(&scratch, &pathlist).map_err(|error| PreparationError(error.to_string()))?;
    let manifest_str = manifest.to_string_lossy().into_owned();
    let verify_argv: Vec<String> = vec![
      repository.to_string_lossy().into_owned(),
      options.commit.clone(),
      options.vault.clone(),
      source.to_string_lossy().into_owned(),
      mirror.to_string_lossy().into_owned(),
      "--public-paths".to_string(),
      scratch.to_string_lossy().into_owned(),
      "--manifest-out".to_string(),
      manifest_str,
      "--prepared-project".to_string(),
      "sot-public".to_string(),
      "--prepared-shape".to_string(),
      "--timeout-seconds".to_string(),
      "120".to_string(),
    ];
    let code = {
      let mut empty: &[u8] = b"";
      verifier_main_with(&verify_argv, &mut empty)
    };
    if code != 0 {
      return perr("public archive verification failed: verifier rejected the staged generation");
    }
    // Retained generation markers.
    fs::write(generation.join("snapshot.commit"), format!("{}\n", options.commit))
      .map_err(|error| PreparationError(error.to_string()))?;
    fs::write(
      generation.join("serve-mcp.sh"),
      "public snapshot marker; not a launcher\n",
    )
    .map_err(|error| PreparationError(error.to_string()))?;
    Ok(())
  };
  match create() {
    Ok(()) => {}
    Err(error) => {
      return perr(format!("{error}; retained generation: {}", generation.display()));
    }
  }
  Ok(Generation {
    path: generation,
    source,
    mirror,
    manifest,
    commit: options.commit.clone(),
  })
}

// ===== CLI =====

/// Stager entrypoint mirroring the Python CLI. `argv` excludes the program
/// name. Prints the generation JSON on success; returns the exit code.
#[must_use]
pub fn stager_main(argv: &[String]) -> i32 {
  let mut options = PrepareOptions {
    repository: PathBuf::new(),
    commit: String::new(),
    vault: String::new(),
    parent: PathBuf::new(),
    git: PathBuf::new(),
    verifier: PathBuf::new(),
  };
  let mut index = 0;
  while index < argv.len() {
    let argument = &argv[index];
    let key = argument.strip_prefix("--").unwrap_or_default();
    let value = {
      index += 1;
      argv.get(index).cloned()
    };
    let Some(value) = value else {
      eprintln!("public generation preparation failed: {key} requires a value");
      return 1;
    };
    match key {
      "repository" => options.repository = PathBuf::from(value),
      "commit" => options.commit = value,
      "vault" => options.vault = value,
      "parent" => options.parent = PathBuf::from(value),
      "git" => options.git = PathBuf::from(value),
      "verifier" => options.verifier = PathBuf::from(value),
      _ => {
        eprintln!("public generation preparation failed: unknown argument --{key}");
        return 1;
      }
    }
    index += 1;
  }
  match prepare(&options) {
    Ok(generation) => {
      println!(
        "{{\"generation\":\"{}\",\"source\":\"{}\",\"mirror\":\"{}\",\"manifest\":\"{}\",\"commit\":\"{}\"}}",
        generation.path.display(),
        generation.source.display(),
        generation.mirror.display(),
        generation.manifest.display(),
        generation.commit,
      );
      0
    }
    Err(error) => {
      eprintln!("public generation preparation failed: {error}");
      1
    }
  }
}
