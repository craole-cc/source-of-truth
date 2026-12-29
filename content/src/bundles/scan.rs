//! Bundle walk and scan orchestration, the Rust replacement for `validate-skill-bundles.py`.
//!
//! The walk is descriptor relative (`openat` with `O_NOFOLLOW`) like the
//! Python original: symlinks and non-regular files fail closed, names must
//! pass `safe_component`, and the five-second scan budget is checked at every
//! directory. Names are processed in Python's `sorted()` order (surrogateescape
//! code points), so the emitted problems and records keep the original
//! sequence.

use {
  super::{
    error::{
      Error,
      Result,
      os_error_message,
    },
    frontmatter,
    json,
    path::safe_component,
    patterns::{
      SKILL_NAME,
      full_match,
    },
  },
  crate::__internal::prelude::*,
  regex::bytes::Regex,
  rustix::fs::{
    AtFlags,
    Dir,
    FileType,
    Mode,
    OFlags,
    openat,
    statat,
  },
  std::{
    ffi::OsStr,
    fs::File,
    io::{
      self,
      Read,
      Write,
    },
    os::unix::ffi::OsStrExt,
    process::ExitCode,
    sync::LazyLock,
    time::{
      Duration,
      Instant,
    },
  },
};

const MAX_BUNDLE_FILES: usize = 512;
const MAX_BUNDLE_BYTES: u64 = 16 * 1024 * 1024;
const MAX_PATH_BYTES: usize = 1024;
const MAX_PATH_DEPTH: usize = 16;
const MAX_SCAN_SECONDS: u64 = 5;
const MAX_RECORDS_BYTES: usize = 4_000_000;
const VISIBILITIES: [&str; 3] = ["public", "internal", "private"];

static SECRET_PATTERNS: LazyLock<Vec<Regex>> = LazyLock::new(|| {
  [
    r"-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----",
    r"gh[pousr]_[A-Za-z0-9_]{20,}",
    r"glpat-[A-Za-z0-9_-]{20,}",
  ]
  .iter()
  .map(|pattern| Regex::new(pattern).expect("secret pattern is valid"))
  .collect()
});

/// One validated bundle: `skill-<name>` with its placement and companion.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Record {
  pub id: String,
  pub visibility: String,
  pub companion: String,
  pub skill_path: PathBuf,
}

impl Record {
  /// The legacy records-file line with the absolute SKILL.md path.
  #[must_use]
  pub fn tsv_absolute(&self) -> String {
    format!(
      "{}\tskill\t{}\t{}\t{}\n",
      self.id,
      self.visibility,
      self.companion,
      self.skill_path.display()
    )
  }

  /// The `--public-records` / `--owner-records` line with the vault-relative path.
  #[must_use]
  pub fn tsv_relative(&self, vault: &Path) -> String {
    let relative = self.skill_path.strip_prefix(vault).map_or_else(
      |_| self.skill_path.to_string_lossy().into_owned(),
      |path| path.to_string_lossy().replace('\\', "/"),
    );
    format!(
      "{}\tskill\t{}\t{}\t{}\n",
      self.id, self.visibility, self.companion, relative
    )
  }
}

/// Scan `vault` for bundle placements in `visibilities`, exactly as the
/// Python `scan()`: every problem is returned alongside the valid records.
pub fn scan(vault: &Path, visibilities: &[&str]) -> (Vec<Record>, Vec<String>) {
  let mut records = Vec::new();
  let mut problems: Vec<String> = Vec::new();
  let mut existing_names: Vec<String> = Vec::new();
  let mut bundle_candidates: Vec<(String, String)> = Vec::new();
  let start = Instant::now();

  for visibility in visibilities {
    let skills_path = vault.join(visibility).join("skills");
    let skills_info = match std::fs::symlink_metadata(&skills_path) {
      Ok(info) => info,
      Err(error) if error.kind() == io::ErrorKind::NotFound => continue,
      Err(_) => {
        problems.push(format!(
          "{visibility}/skills: skills directory could not be inspected safely"
        ));
        continue;
      }
    };
    if skills_info.file_type().is_symlink() || !skills_info.is_dir() {
      problems.push(format!("{visibility}/skills: skills path must be a real directory"));
      continue;
    }
    let Ok(skills) = open_relative_directory(vault, &[visibility, "skills"]) else {
      problems.push(format!(
        "{visibility}/skills: skills directory could not be opened safely"
      ));
      continue;
    };
    // Any unsafe name or unreadable entry aborts this listing as one problem,
    // like Python's try around the whole directory loop.
    let classified = classify_listings(
      &skills,
      visibility,
      &mut existing_names,
      &mut bundle_candidates,
      &mut problems,
    );
    if classified.is_err() {
      problems.push(format!("{visibility}/skills: directory contains an unsafe path"));
    }
  }

  for (visibility, name) in bundle_candidates {
    let display = format!("{visibility}/skills/{name}");
    if !full_match(SKILL_NAME, &name) || name.chars().count() > 64 || name.contains("--") {
      problems.push(format!(
        "{display}: bundle directory name is not a valid Agent Skills name"
      ));
      continue;
    }
    if existing_names.contains(&name) {
      problems.push(format!("{display}: name collides with a standalone skill"));
      continue;
    }
    let components = [visibility.as_str(), "skills", name.as_str()];
    let Ok(root) = open_relative_directory(vault, &components) else {
      problems.push(format!("{display}: bundle could not be read safely"));
      continue;
    };
    match scan_bundle(&root, &name, &visibility, start) {
      Err(Error::Io { .. }) => problems.push(format!("{display}: bundle could not be read safely")),
      Err(error) => problems.push(format!("{display}: {error}")),
      Ok((frontmatter_fields, companion)) => {
        if frontmatter_fields.get("name").map(String::as_str) != Some(name.as_str()) {
          problems.push(format!("{display}: SKILL.md name must match its directory"));
          continue;
        }
        records.push(Record {
          id: format!("skill-{name}"),
          visibility: visibility.clone(),
          companion,
          skill_path: vault.join(&visibility).join("skills").join(&name).join("SKILL.md"),
        });
      }
    }
  }

  (records, problems)
}

/// Python's `sorted(os.listdir(...))` order on surrogateescape strings:
/// undecodable byte `b` sorts as `chr(0xDC00 + b)`.
fn python_sort_key(name: &[u8]) -> Vec<u32> {
  name
    .iter()
    .map(|&byte| {
      if byte < 0x80 {
        u32::from(byte)
      } else {
        0xDC00 + u32::from(byte)
      }
    })
    .collect()
}

fn dir_names(directory: &File) -> std::result::Result<Vec<Vec<u8>>, io::Error> {
  let mut entries = Dir::read_from(directory)?;
  let mut names = Vec::new();
  while let Some(entry) = entries.read() {
    let entry = entry?;
    let name = entry.file_name().to_bytes();
    if name != b"." && name != b".." {
      names.push(name.to_vec());
    }
  }
  names.sort_by_key(|name| python_sort_key(name));
  Ok(names)
}

#[allow(clippy::case_sensitive_file_extension_comparisons)]
fn classify_listings(
  skills: &File,
  visibility: &str,
  existing_names: &mut Vec<String>,
  bundle_candidates: &mut Vec<(String, String)>,
  problems: &mut Vec<String>,
) -> Result<()> {
  let names = dir_names(skills).map_err(|source| Error::Io { source })?;
  for raw in names {
    let name_str = std::str::from_utf8(&raw).map_err(|_| Error::invalid("bundle path is not valid UTF-8"))?;
    safe_component(&raw)?;
    let stat = statat(skills, OsStr::from_bytes(&raw), AtFlags::SYMLINK_NOFOLLOW)
      .map_err(|source| Error::Io { source: source.into() })?;
    let kind = FileType::from_raw_mode(stat.st_mode);
    if name_str == ".gitkeep" && kind == FileType::RegularFile && stat.st_size == 0 {
      continue;
    }
    if kind == FileType::RegularFile && name_str.ends_with(".md") {
      existing_names.push(name_str[..name_str.len() - 3].to_owned());
      continue;
    }
    if kind == FileType::Symlink {
      problems.push(format!("{visibility}/skills/{name_str}: symlink is not allowed"));
      continue;
    }
    if kind != FileType::Directory {
      problems.push(format!(
        "{visibility}/skills/{name_str}: expected a skill bundle directory"
      ));
      continue;
    }
    bundle_candidates.push((visibility.to_owned(), name_str.to_owned()));
  }
  Ok(())
}

fn open_relative_directory(root: &Path, parts: &[&str]) -> Result<File> {
  let file = openat(
    rustix::fs::CWD,
    root,
    OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
    Mode::empty(),
  )
  .map(File::from)
  .map_err(|source| Error::Io { source: source.into() })?;
  let mut current = file;
  for part in parts {
    current = open_child(&current, OsStr::new(part), true)?;
  }
  Ok(current)
}

fn open_child(directory: &File, name: &OsStr, directory_child: bool) -> Result<File> {
  let flags = OFlags::RDONLY
    | OFlags::NOFOLLOW
    | OFlags::CLOEXEC
    | if directory_child {
      OFlags::DIRECTORY
    } else {
      OFlags::NONBLOCK
    };
  let fd = openat(directory, name, flags, Mode::empty())
    .map_err(|_| Error::invalid("bundle path changed or cannot be opened without following links"))?;
  let file = File::from(fd);
  let stat = rustix::fs::fstat(&file)
    .map_err(|_| Error::invalid("bundle path changed or cannot be opened without following links"))?;
  let kind = FileType::from_raw_mode(stat.st_mode);
  if (directory_child && kind != FileType::Directory) || (!directory_child && kind != FileType::RegularFile) {
    return Err(Error::invalid("bundle contains a non-regular file or directory"));
  }
  Ok(file)
}

fn read_file(root: &File, parts: &[&str], limit: usize) -> Result<Vec<u8>> {
  let (name, parents) = parts.split_last().expect("read_file needs a file name");
  read_through(root, parents, name, limit)
}

fn read_through(directory: &File, parents: &[&str], name: &str, limit: usize) -> Result<Vec<u8>> {
  let Some((first, rest)) = parents.split_first() else {
    return read_whole_file(directory, name, limit);
  };
  let child = open_child(directory, OsStr::new(first), true)?;
  read_through(&child, rest, name, limit)
}

fn read_whole_file(directory: &File, name: &str, limit: usize) -> Result<Vec<u8>> {
  let mut file = open_child(directory, OsStr::new(name), false)?;
  let mut out = Vec::new();
  let mut buffer = vec![0_u8; 65_536];
  let mut remaining = limit + 1;
  while remaining > 0 {
    let window = remaining.min(buffer.len());
    let chunk = file
      .read(&mut buffer[..window])
      .map_err(|source| Error::Io { source })?;
    if chunk == 0 {
      break;
    }
    out.extend_from_slice(&buffer[..chunk]);
    remaining -= chunk;
  }
  Ok(out)
}

fn list_bundle(root: &File, start: Instant) -> Result<Vec<(String, Vec<String>)>> {
  let mut files: Vec<(String, Vec<String>)> = Vec::new();
  let mut total_size = 0_u64;
  let mut normalized_paths: Vec<String> = Vec::new();
  walk_bundle(
    root,
    root,
    &[],
    start,
    &mut files,
    &mut total_size,
    &mut normalized_paths,
  )?;
  Ok(files)
}

fn walk_bundle(
  root: &File,
  directory: &File,
  prefix: &[String],
  start: Instant,
  files: &mut Vec<(String, Vec<String>)>,
  total_size: &mut u64,
  normalized_paths: &mut Vec<String>,
) -> Result<()> {
  if start.elapsed() > Duration::from_secs(MAX_SCAN_SECONDS) {
    return Err(Error::invalid("bundle scan exceeded the five-second limit"));
  }
  let names = dir_names(directory).map_err(|_| Error::invalid("bundle directory could not be read"))?;
  for raw in names {
    let name = std::str::from_utf8(&raw).map_err(|_| Error::invalid("bundle path is not valid UTF-8"))?;
    let normalized_component = safe_component(&raw)?;
    let mut parts = prefix.to_vec();
    parts.push(name.to_owned());
    if parts.len() > MAX_PATH_DEPTH {
      return Err(Error::invalid("bundle path exceeds the 16-component limit"));
    }
    let relative = parts.join("/");
    let mut normalized_parts = prefix.to_vec();
    normalized_parts.push(normalized_component);
    let joined_path = normalized_parts.join("/");
    if normalized_paths.contains(&joined_path) {
      return Err(Error::invalid("bundle contains duplicate normalized paths"));
    }
    normalized_paths.push(joined_path);
    if relative.len() > MAX_PATH_BYTES {
      return Err(Error::invalid("bundle path exceeds the 1024-byte limit"));
    }
    let entry_stat = statat(directory, OsStr::from_bytes(&raw), AtFlags::SYMLINK_NOFOLLOW)
      .map_err(|_| Error::invalid("bundle path changed during validation"))?;
    let kind = FileType::from_raw_mode(entry_stat.st_mode);
    if kind == FileType::Symlink {
      return Err(Error::invalid("bundle contains a symlink"));
    }
    if kind == FileType::Directory {
      let child = open_child(directory, OsStr::from_bytes(&raw), true)?;
      walk_bundle(root, &child, &parts, start, files, total_size, normalized_paths)?;
      continue;
    }
    if kind != FileType::RegularFile {
      return Err(Error::invalid("bundle contains a non-regular file"));
    }
    let size =
      u64::try_from(entry_stat.st_size).map_err(|_| Error::invalid("bundle path changed during validation"))?;
    if size > MAX_BUNDLE_BYTES || *total_size > MAX_BUNDLE_BYTES - size {
      return Err(Error::invalid("bundle exceeds the 16 MiB size limit"));
    }
    if files.len() >= MAX_BUNDLE_FILES {
      return Err(Error::invalid("bundle exceeds the 512-file limit"));
    }
    let string_parts: Vec<&str> = parts.iter().map(String::as_str).collect();
    let content = read_file(
      root,
      &string_parts,
      usize::try_from(MAX_BUNDLE_BYTES - *total_size).unwrap_or(usize::MAX),
    )?;
    if content.len() as u64 != size {
      return Err(Error::invalid("bundle file changed during validation"));
    }
    if SECRET_PATTERNS.iter().any(|pattern| pattern.is_match(&content)) {
      return Err(Error::invalid(format!(
        "{relative}: possible private key or provider token"
      )));
    }
    *total_size += content.len() as u64;
    files.push((relative, parts));
  }
  Ok(())
}

fn scan_bundle(
  root: &File,
  name: &str,
  visibility: &str,
  start: Instant,
) -> Result<(BTreeMap<String, String>, String)> {
  let files = list_bundle(root, start)?;
  if !files.iter().any(|(path, _)| path == "SKILL.md") {
    return Err(Error::invalid("bundle requires one root SKILL.md"));
  }
  if files.iter().any(|(path, _)| path.ends_with("/SKILL.md")) {
    return Err(Error::invalid(
      "nested SKILL.md files are not supported in this validation slice",
    ));
  }
  let skill_content = read_whole_file(
    root,
    "SKILL.md",
    usize::try_from(MAX_BUNDLE_BYTES).unwrap_or(usize::MAX),
  )?;
  let frontmatter_fields = frontmatter::parse(&skill_content)?;
  if frontmatter_fields.get("name").map(String::as_str) != Some(name) {
    return Err(Error::invalid("SKILL.md name must match its directory"));
  }
  let metadata_raw = frontmatter_fields.get("metadata.sot").map_or_default(String::as_str);
  let metadata = json::validate(metadata_raw, name, visibility)?;
  let companion = metadata
    .get("companion")
    .and_then(json::Json::as_str)
    .unwrap_or_default()
    .to_owned();
  Ok((frontmatter_fields, companion))
}

/// Legacy records payload for `content::validate`.
///
/// Absolute record lines and `"{problem}: bundle validation failed"`
/// violations, mirroring mode 3. The Python resolve crashes its process
/// before the try, which surfaced in `validate()` as the single
/// "helper could not complete" violation.
#[must_use]
pub fn scan_all(vault: &Path) -> (String, Vec<String>) {
  let Ok(resolved) = vault.canonicalize() else {
    return (
      String::new(),
      vec!["skill bundle validation failed: helper could not complete".to_owned()],
    );
  };
  let (records, problems) = scan(&resolved, &VISIBILITIES);
  let mut text = String::new();
  for record in &records {
    text.push_str(&record.tsv_absolute());
  }
  let lines = problems
    .iter()
    .map(|problem| format!("{problem}: bundle validation failed"))
    .collect();
  (text, lines)
}

fn bounded_failure() -> String {
  "public bundle validator failed or exceeded its output limit; no partial result was returned".to_owned()
}

/// Records for the public tier, mirroring `--public-records` behind
/// `run_bounded_stdout`: any problem or oversized output maps to the single
/// bounded-runner failure message.
///
/// # Errors
///
/// Returns the bounded-runner failure message when the vault cannot be
/// canonicalized, scanning reports any problem, or the records exceed the
/// size limit.
pub fn public_records(vault: &Path) -> std::result::Result<String, String> {
  records_for_visibility(vault, "public")
}

/// Owner variant; the visibility vocabulary is checked before scanning, like
/// the CLI.
///
/// # Errors
///
/// Returns the visibility error when `visibility` is neither `internal` nor
/// `private`, or the bounded-runner failure message as in `public_records`.
pub fn owner_records(vault: &Path, visibility: &str) -> std::result::Result<String, String> {
  if !matches!(visibility, "internal" | "private") {
    return Err("owner bundle visibility must be internal or private".to_owned());
  }
  records_for_visibility(vault, visibility)
}

fn records_for_visibility(vault: &Path, visibility: &str) -> std::result::Result<String, String> {
  let resolved = vault.canonicalize().map_err(|_| bounded_failure())?;
  let (records, problems) = scan(&resolved, &[visibility]);
  if !problems.is_empty() {
    return Err(bounded_failure());
  }
  let mut text = String::new();
  for record in &records {
    text.push_str(&record.tsv_relative(&resolved));
  }
  if text.len() > MAX_RECORDS_BYTES {
    return Err(bounded_failure());
  }
  Ok(text)
}

/// The CLI: three modes with the Python contract's exact messages and exits.
pub fn run(args: impl IntoIterator<Item = std::ffi::OsString>, out: &mut impl Write, err: &mut impl Write) -> ExitCode {
  ExitCode::from(run_code(args, out, err))
}

/// The CLI's process exit code (0 ok, 1 validation failure, 2 usage).
pub fn run_code(args: impl IntoIterator<Item = std::ffi::OsString>, out: &mut impl Write, err: &mut impl Write) -> u8 {
  let args: Vec<std::ffi::OsString> = args.into_iter().collect();
  let argument = |index: usize| args.get(index).and_then(|value| value.to_str());

  if args.len() == 2 && argument(0) == Some("--public-records") {
    return records_mode(
      Path::new(&args[1]),
      "public",
      "public bundle validation failed",
      out,
      err,
    );
  }
  if args.len() == 3 && argument(0) == Some("--owner-records") {
    let visibility = argument(1).unwrap_or_default();
    if visibility != "internal" && visibility != "private" {
      let _ = writeln!(err, "owner bundle visibility must be internal or private");
      return 2;
    }
    return records_mode(
      Path::new(&args[2]),
      visibility,
      "owner bundle validation failed",
      out,
      err,
    );
  }
  if args.len() != 2 {
    let _ = writeln!(
      err,
      "Usage: validate-skill-bundles [--public-records | --owner-records internal|private] VAULT_ROOT [BUNDLE_RECORDS]"
    );
    return 2;
  }

  // Legacy mode: problems and errors are plain stdout violations and the exit
  // code stays 0 even when validation fails. The vault resolve sits outside
  // the Python try, so a missing vault crashes there: match the observables
  // (empty stdout, exit 1, the exception repr as the final stderr line).
  let vault = Path::new(&args[0]);
  let output = Path::new(&args[1]);
  let resolved = match vault.canonicalize() {
    Ok(path) => path,
    Err(error) => {
      let _ = writeln!(err, "FileNotFoundError: {}", os_error_message(&error, vault));
      return 1;
    }
  };
  let (records, problems) = scan(&resolved, &VISIBILITIES);
  let mut text = String::new();
  for record in &records {
    text.push_str(&record.tsv_absolute());
  }
  if let Err(error) = std::fs::write(output, text) {
    let _ = writeln!(
      out,
      "skill bundle validation failed: {}",
      os_error_message(&error, output)
    );
    return 0;
  }
  for problem in &problems {
    let _ = writeln!(out, "{problem}: bundle validation failed");
  }
  0
}

fn records_mode(vault: &Path, visibility: &str, failure: &str, out: &mut impl Write, err: &mut impl Write) -> u8 {
  let Ok(resolved) = vault.canonicalize() else {
    let _ = writeln!(err, "{failure}");
    return 1;
  };
  let (records, problems) = scan(&resolved, &[visibility]);
  if !problems.is_empty() {
    for problem in &problems {
      let _ = writeln!(err, "{problem}: bundle validation failed");
    }
    return 1;
  }
  for record in &records {
    let _ = write!(out, "{}", record.tsv_relative(&resolved));
  }
  0
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn record_lines_keep_both_path_forms() {
    let record = Record {
      id: "skill-demo".to_owned(),
      visibility: "public".to_owned(),
      companion: String::new(),
      skill_path: PathBuf::from("/vault/public/skills/demo/SKILL.md"),
    };
    assert_eq!(
      record.tsv_absolute(),
      "skill-demo\tskill\tpublic\t\t/vault/public/skills/demo/SKILL.md\n"
    );
    assert_eq!(
      record.tsv_relative(Path::new("/vault")),
      "skill-demo\tskill\tpublic\t\tpublic/skills/demo/SKILL.md\n"
    );
  }

  #[test]
  fn sort_key_matches_surrogateescape_order() {
    let mut names: Vec<Vec<u8>> = vec![b"\xff".to_vec(), "é".as_bytes().to_vec(), b"a".to_vec()];
    names.sort_by_key(|name| python_sort_key(name));
    assert_eq!(names, vec![b"a".to_vec(), "é".as_bytes().to_vec(), b"\xff".to_vec()]);
  }

  #[test]
  fn open_child_rejects_fifo_without_blocking() {
    // The regular-file-to-FIFO race fails closed here: O_NONBLOCK lets the
    // open return, and the post-open type check rejects the swap.
    let dir = std::env::temp_dir().join(format!("bundles-fifo-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir(&dir).expect("temp dir");
    let fifo = dir.join("race");
    let created = std::process::Command::new("mkfifo")
      .arg(&fifo)
      .status()
      .expect("mkfifo runs");
    assert!(created.success(), "fifo is created");
    let parent = File::open(&dir).expect("open temp dir");
    let error = open_child(&parent, OsStr::new("race"), false).expect_err("fifo must fail closed");
    assert_eq!(error.to_string(), "bundle contains a non-regular file or directory");
    let _ = std::fs::remove_dir_all(&dir);
  }
}
