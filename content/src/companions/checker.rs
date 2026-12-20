//! Read skill records and safely compare public content with private companions.
use {
  super::{
    error::{
      Error,
      Result,
    },
    matcher::{
      Match,
      Matcher,
      normalize_private,
    },
  },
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
    collections::HashMap,
    env,
    ffi::OsStr,
    fs::{
      self,
      File,
      OpenOptions,
    },
    io::{
      self,
      BufRead,
      BufReader,
      Read,
      Write,
    },
    os::unix::{
      ffi::OsStrExt,
      fs::OpenOptionsExt,
    },
    path::Path,
    process::ExitCode,
  },
};

const BODY_LIMIT: u64 = 65_536;
const HEADER_LIMIT: usize = 65_536;
const MAX_FILES: usize = 512;
const MAX_BYTES: u64 = 16 * 1024 * 1024;
const MAX_DEPTH: usize = 16;

fn read_error(path: &Path, source: io::Error) -> Error {
  Error::Io {
    path: path.into(),
    source,
  }
}
fn body_reader(path: &Path) -> Result<BufReader<File>> {
  let file = File::open(path).map_err(|source| read_error(path, source))?;
  let mut reader = BufReader::new(file);
  let mut header = 0;
  loop {
    let mut line = Vec::new();
    let read = reader
      .by_ref()
      .take((HEADER_LIMIT + 1 - header) as u64)
      .read_until(b'\n', &mut line)
      .map_err(|source| read_error(path, source))?;
    header += read;
    if read == 0 {
      return Err(Error::Invalid);
    }
    if header == read && line != b"---\n" && line != b"---\r\n" {
      return Err(Error::Invalid);
    }
    if header != read && (line == b"---\n" || line == b"---\r\n") {
      return Ok(reader);
    }
    if header > HEADER_LIMIT {
      return Err(Error::Invalid);
    }
  }
}
fn private_body(path: &Path) -> Result<Vec<u8>> {
  let mut bytes = Vec::new();
  body_reader(path)?
    .take(BODY_LIMIT + 1)
    .read_to_end(&mut bytes)
    .map_err(|source| read_error(path, source))?;
  if bytes.len() as u64 > BODY_LIMIT {
    return Err(Error::TooLarge);
  }
  Ok(normalize_private(&bytes))
}
fn scan(reader: &mut impl Read, needle: &[u8], expected: Option<u64>) -> Result<Match> {
  let mut matcher = Matcher::new(needle);
  let mut buffer = [0_u8; 8192];
  let mut count = 0_u64;
  loop {
    let limit = expected.map_or(buffer.len(), |size| {
      usize::try_from(size.saturating_sub(count).saturating_add(1))
        .unwrap_or(usize::MAX)
        .min(buffer.len())
    });
    let read = reader
      .read(&mut buffer[..limit])
      .map_err(|source| read_error(Path::new("<content>"), source))?;
    if read == 0 {
      break;
    }
    count = count.saturating_add(read as u64);
    if expected.is_some_and(|n| count > n) {
      return Err(Error::Invalid);
    }
    matcher.push(&buffer[..read]);
    // The original scanner returns after a full match, including for sidecars.
    if matcher.has_full_match() {
      return Ok(Match::Full);
    }
  }
  if expected.is_some_and(|n| count != n) {
    return Err(Error::Invalid);
  }
  Ok(matcher.finish())
}
fn sidecars(path: &Path, needle: &[u8]) -> Result<Match> {
  if path.file_name().is_none_or(|v| v != "SKILL.md")
    || path
      .parent()
      .and_then(Path::parent)
      .and_then(Path::file_name)
      .is_none_or(|v| v != "skills")
  {
    return Ok(Match::None);
  }
  let root = path.parent().ok_or(Error::Invalid)?;
  let dir = OpenOptions::new()
    .read(true)
    .custom_flags(
      (OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC)
        .bits()
        .cast_signed(),
    )
    .open(root)
    .map_err(|source| read_error(root, source))?;
  walk(&dir, needle, 0, true, &mut 0, &mut 0)
}
fn walk(dir: &File, needle: &[u8], depth: usize, root: bool, files: &mut usize, bytes: &mut u64) -> Result<Match> {
  if depth > MAX_DEPTH {
    return Err(Error::Invalid);
  }
  let mut entries = Dir::read_from(dir).map_err(|source| read_error(Path::new("<directory>"), source.into()))?;
  let mut names = Vec::new();
  while let Some(entry) = entries.read() {
    let entry = entry.map_err(|source| read_error(Path::new("<directory>"), source.into()))?;
    let name = entry.file_name().to_bytes();
    if name != b"." && name != b".." && !(root && name == b"SKILL.md") {
      names.push(name.to_vec());
    }
  }
  names.sort();
  for raw in names {
    let name = std::ffi::OsStr::from_bytes(&raw);
    let stat =
      statat(dir, name, AtFlags::SYMLINK_NOFOLLOW).map_err(|source| read_error(Path::new("<entry>"), source.into()))?;
    let kind = FileType::from_raw_mode(stat.st_mode);
    if kind == FileType::Directory {
      let child = openat(
        dir,
        name,
        OFlags::RDONLY | OFlags::DIRECTORY | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
      )
      .map(File::from)
      .map_err(|source| read_error(Path::new("<directory>"), source.into()))?;
      let result = walk(&child, needle, depth + 1, false, files, bytes)?;
      if result != Match::None {
        return Ok(result);
      }
    } else if kind == FileType::RegularFile {
      *files += 1;
      let size = u64::try_from(stat.st_size).map_err(|source| Error::Size { source })?;
      if *files > MAX_FILES || size > MAX_BYTES.saturating_sub(*bytes) {
        return Err(Error::Invalid);
      }
      let mut file = openat(
        dir,
        name,
        OFlags::RDONLY | OFlags::NONBLOCK | OFlags::NOFOLLOW | OFlags::CLOEXEC,
        Mode::empty(),
      )
      .map(File::from)
      .map_err(|source| read_error(Path::new("<file>"), source.into()))?;
      if !file
        .metadata()
        .map_err(|source| read_error(Path::new("<file>"), source))?
        .is_file()
      {
        return Err(Error::Invalid);
      }
      let result = scan(&mut file, needle, Some(size))?;
      if result != Match::None {
        return Ok(result);
      }
      *bytes += size;
    } else {
      return Err(Error::Invalid);
    }
  }
  Ok(Match::None)
}
pub(crate) fn check(entries: &Path, stdout: &mut impl Write) -> Result<()> {
  let text = fs::read_to_string(entries).map_err(|source| read_error(entries, source))?;
  let mut records = HashMap::new();
  let mut public = Vec::new();
  for line in text.split_terminator('\n') {
    let fields: Vec<_> = line.split('\t').collect();
    if fields.len() < 5 {
      continue;
    }
    records
      .entry(fields[0])
      .or_insert_with(|| (fields[1], fields[2], Path::new(fields[4])));
    if fields[1] == "skill" && fields[2] == "public" && !fields[3].is_empty() {
      public.push((fields[3], Path::new(fields[4])));
    }
  }
  for (companion, path) in public {
    let Some(("skill", "private", private)) = records.get(companion) else {
      continue;
    };
    let content = match private_body(private) {
      Ok(value) => value,
      Err(Error::TooLarge) => {
        let _ = writeln!(
          stdout,
          "{}: companion: private body exceeds the 65536-byte exact-copy check limit",
          path.display()
        );
        continue;
      }
      Err(_) => {
        let _ = writeln!(
          stdout,
          "{}: companion: could not safely inspect the private body",
          path.display()
        );
        continue;
      }
    };
    if content.len() < 80 {
      continue;
    }
    let result = body_reader(path)
      .and_then(|mut reader| scan(&mut reader, &content, None))
      .and_then(|result| {
        if result == Match::None {
          sidecars(path, &content)
        } else {
          Ok(result)
        }
      });
    match result {
      Ok(Match::Full) => {
        let _ = writeln!(
          stdout,
          "{}: companion: body contains a full private companion body",
          path.display()
        );
      }
      Ok(Match::Excerpt) => {
        let _ = writeln!(
          stdout,
          "{}: companion: possible exact private companion excerpt of at least 160 bytes; owner review required",
          path.display()
        );
      }
      Ok(Match::None) => {}
      Err(_) => {
        let _ = writeln!(
          stdout,
          "{}: companion: could not safely inspect the public body",
          path.display()
        );
      }
    }
  }
  Ok(())
}
pub fn run(
  args: impl Iterator<Item = std::ffi::OsString>,
  stdout: &mut impl Write,
  stderr: &mut impl Write,
) -> ExitCode {
  let args: Vec<_> = args.collect();
  if args.len() != 1 {
    let _ = writeln!(stderr, "Usage: check-skill-companion-bodies ENTRIES_TSV");
    return ExitCode::from(2);
  }
  match check(Path::new(&args[0]), stdout) {
    Ok(()) => ExitCode::SUCCESS,
    Err(error) => {
      let _ = writeln!(stderr, "Cannot inspect skill companion metadata: {error}");
      ExitCode::from(2)
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  #[test]
  fn checks_full_excerpt_short_and_redaction() {
    let dir = env::temp_dir().join(format!("companion-{}", std::process::id()));
    fs::create_dir_all(&dir).unwrap();
    let private = dir.join("private.md");
    let public = dir.join("public.md");
    let entries = dir.join("entries");
    let content: String = (0..220).map(|n| char::from(b'!' + (n % 80))).collect();
    fs::write(&private, format!("---\nname: private\n---\n{content}\n")).unwrap();
    fs::write(
      &entries,
      format!(
        "p\tskill\tprivate\t\t{}\nu\tskill\tpublic\tp\t{}\n",
        private.display(),
        public.display()
      ),
    )
    .unwrap();
    let mut out = Vec::new();
    fs::write(&public, format!("---\nname: public\n---\n{content}")).unwrap();
    check(&entries, &mut out).unwrap();
    let result = String::from_utf8(out).unwrap();
    assert!(result.contains("body contains a full"));
    assert!(!result.contains(&content));
    let mut out = Vec::new();
    fs::write(&public, format!("---\nname: public\n---\n{}", &content[10..170])).unwrap();
    check(&entries, &mut out).unwrap();
    assert!(String::from_utf8_lossy(&out).contains("at least 160 bytes"));
    let mut out = Vec::new();
    fs::write(&public, format!("---\nname: public\n---\n{}", &content[10..169])).unwrap();
    check(&entries, &mut out).unwrap();
    assert_eq!(out, Vec::<u8>::new());
    fs::write(&private, format!("---\n---\n{}", &content[..79])).unwrap();
    fs::write(&public, format!("---\n---\n{}", &content[..79])).unwrap();
    let mut out = Vec::new();
    check(&entries, &mut out).unwrap();
    assert_eq!(out, Vec::<u8>::new());
    fs::write(&private, format!("---\n---\n{}", &content[..80])).unwrap();
    fs::write(&public, format!("---\n---\n{}", &content[..80])).unwrap();
    check(&entries, &mut out).unwrap();
    assert!(String::from_utf8_lossy(&out).contains("body contains a full"));
    fs::write(&private, format!("---\n---\n{}", "x".repeat(65_537))).unwrap();
    let mut out = Vec::new();
    check(&entries, &mut out).unwrap();
    assert!(String::from_utf8_lossy(&out).contains("65536-byte"));
    fs::remove_dir_all(dir).unwrap();
  }
  #[test]
  fn bundle_sidecars_are_bounded_and_do_not_follow_symlinks() {
    let root = env::temp_dir().join(format!("sidecars-{}", std::process::id()));
    let dir = root.join("skills").join("public");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("SKILL.md");
    fs::write(&path, "---\n---\n").unwrap();
    let private = b"synthetic secret ".repeat(15);
    fs::write(dir.join("guide"), &private).unwrap();
    assert_eq!(sidecars(&path, &private).unwrap(), Match::Full);
    fs::remove_file(dir.join("guide")).unwrap();
    std::os::unix::fs::symlink("/etc/passwd", dir.join("link")).unwrap();
    assert!(sidecars(&path, &private).is_err());
    fs::remove_dir_all(root).unwrap();
  }
  #[test]
  fn entry_cli_and_file_count_limit() {
    let mut out = Vec::new();
    let mut err = Vec::new();
    assert_eq!(
      run(Vec::<std::ffi::OsString>::new().into_iter(), &mut out, &mut err),
      ExitCode::from(2)
    );
    assert!(String::from_utf8_lossy(&err).contains("Usage:"));
    let root = env::temp_dir().join(format!("sidecar-limits-{}", std::process::id()));
    let dir = root.join("skills").join("public");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("SKILL.md");
    fs::write(&path, "---\n---\n").unwrap();
    for i in 0..=MAX_FILES {
      fs::write(dir.join(format!("{i:04}")), b"").unwrap();
    }
    assert!(sidecars(&path, b"private body").is_err());
    fs::remove_dir_all(root).unwrap();
  }

  #[test]
  fn sidecar_depth_and_byte_limits_fail_closed() {
    let root = env::temp_dir().join(format!("sidecar-depth-bytes-{}", std::process::id()));
    let dir = root.join("skills").join("public");
    fs::create_dir_all(&dir).unwrap();
    let path = dir.join("SKILL.md");
    fs::write(&path, "---\n---\n").unwrap();
    let oversized = File::create(dir.join("oversized")).unwrap();
    oversized.set_len(MAX_BYTES + 1).unwrap();
    assert!(sidecars(&path, b"private body").is_err());
    fs::remove_file(dir.join("oversized")).unwrap();
    let mut nested = dir;
    for _ in 0..=MAX_DEPTH {
      nested.push("d");
      fs::create_dir(&nested).unwrap();
    }
    assert!(sidecars(&path, b"private body").is_err());
    fs::remove_dir_all(root).unwrap();
  }

  #[test]
  fn full_match_returns_before_checking_later_sidecar_bytes() {
    let needle = b"private synthetic body".repeat(8);
    let mut content = needle.as_slice();
    assert_eq!(scan(&mut content, &needle, Some(1_000)).unwrap(), Match::Full);
  }

  #[test]
  fn unreadable_or_unresolved_companions_do_not_disclose_content() {
    let root = env::temp_dir().join(format!("companion-errors-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    let entries = root.join("entries");
    let public = root.join("public.md");
    fs::write(&public, "---\n---\npublic content\n").unwrap();
    fs::write(&entries, format!("u\tskill\tpublic\tmissing\t{}\n", public.display())).unwrap();
    let mut out = Vec::new();
    check(&entries, &mut out).unwrap();
    assert_eq!(out, Vec::<u8>::new());
    fs::write(
      &entries,
      format!(
        "p\tskill\tprivate\t\t{}\nu\tskill\tpublic\tp\t{}\n",
        root.join("missing.md").display(),
        public.display()
      ),
    )
    .unwrap();
    check(&entries, &mut out).unwrap();
    assert!(String::from_utf8_lossy(&out).contains("could not safely inspect the private body"));
    fs::remove_dir_all(root).unwrap();
  }

  #[test]
  fn closing_delimiter_may_end_one_byte_past_header_limit() {
    let root = env::temp_dir().join(format!("companion-header-{}", std::process::id()));
    fs::create_dir_all(&root).unwrap();
    let path = root.join("skill.md");
    fs::write(&path, format!("---\n{}\n---\nbody", "x".repeat(HEADER_LIMIT - 8))).unwrap();
    assert_eq!(private_body(&path).unwrap(), b"body");
    fs::remove_dir_all(root).unwrap();
  }
}
