//! Count always-on rule bytes and tokens using the pinned offline vocabulary.
use crate::__internal::prelude::*;

const CACHE_KEY: &str = "fb374d419588a4632f3f557e76b4b70aebbca790";
const HASH: [u8; 32] = [
  0x44, 0x6a, 0x95, 0x38, 0xcb, 0x6c, 0x34, 0x8e, 0x35, 0x16, 0x12, 0x0d, 0x7c, 0x08, 0xb0, 0x9f, 0x57, 0xc3, 0x64,
  0x95, 0xe2, 0xac, 0xff, 0xfe, 0x59, 0xa5, 0xbf, 0x8b, 0x0c, 0xfb, 0x1a, 0x2d,
];

#[derive(Parser)]
#[command(about = "Bound the source size and o200k_base token count of always-on rules")]
struct Args {
  #[arg(long)]
  library: Option<PathBuf>,
  #[arg(long, default_value_t = 2048)]
  max_bytes: usize,
  #[arg(long, default_value_t = 512)]
  max_tokens: usize,
}
/// The selected vault, resolved in-process through `configuration` so the
/// checker honors `APP_CONFIG`/`APP_VAULT_ROOT` exactly like the app does.
fn selected_library(explicit: Option<PathBuf>) -> Result<PathBuf> {
  if let Some(path) = explicit {
    return Ok(path);
  }
  let root = Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("xtask parent");
  configuration::vault::select_vault_with_config(root, None)
    .map(|choice| choice.path)
    .map_err(|source| Error::Invalid {
      message: Box::leak(format!("{source}").into_boxed_str()),
    })
}
fn io_error(operation: &'static str, path: &Path, source: io::Error) -> Error {
  Error::Io {
    operation,
    path: path.to_path_buf(),
    source,
  }
}
fn tokenizer() -> Result<CoreBPE> {
  let cache = configuration::external_os("TIKTOKEN_CACHE_DIR")
    .filter(|v| !v.is_empty())
    .ok_or(Error::Invalid {
      message: Box::leak(
        format!(
          "TIKTOKEN_CACHE_DIR is unset; use the pinned {} development environment",
          configuration::APP_NAME
        )
        .into_boxed_str(),
      ),
    })?;
  let cache = PathBuf::from(cache);
  let root = fs::canonicalize(&cache)
    .map_err(|source| io_error("cannot resolve the pinned o200k_base tokenizer cache", &cache, source))?;
  if !root.is_dir() || !root.starts_with("/nix/store") {
    return Err(Error::Invalid {
      message: "the o200k_base tokenizer cache must resolve to an immutable Nix store directory",
    });
  }
  let path = root.join(CACHE_KEY);
  let resolved = fs::canonicalize(&path)
    .map_err(|source| io_error("cannot read the pinned o200k_base tokenizer cache", &path, source))?;
  if !resolved.starts_with("/nix/store") {
    return Err(Error::Invalid {
      message: "the o200k_base tokenizer data must resolve into the immutable Nix store",
    });
  }
  let bytes = fs::read(&resolved)
    .map_err(|source| io_error("cannot read the pinned o200k_base tokenizer cache", &resolved, source))?;
  verify_hash(&bytes, &HASH)?;
  let text = std::str::from_utf8(&bytes).map_err(|source| Error::Utf8 { source })?;
  let mut ranks = FxHashMap::default();
  for line in text.lines() {
    let (word, rank) = line.split_once(' ').ok_or(Error::Invalid {
      message: "invalid tokenizer vocabulary",
    })?;
    let word = STANDARD.decode(word).map_err(|source| Error::Vocabulary { source })?;
    let rank = rank.parse().map_err(|source| Error::Rank { source })?;
    ranks.insert(word, rank);
  }
  CoreBPE::new(ranks, FxHashMap::default(), O200K_BASE_PAT_STR).map_err(|source| Error::Tokenizer {
    source: source.into_boxed_dyn_error(),
  })
}
fn verify_hash(bytes: &[u8], expected: &[u8]) -> Result<()> {
  if Sha256::digest(bytes).as_slice() != expected {
    return Err(Error::Invalid {
      message: "the cached o200k_base tokenizer does not match its pinned SHA-256",
    });
  }
  Ok(())
}
fn always(source: &str) -> Result<bool> {
  // Match Python splitlines, including Unicode line separators that may precede `always:`.
  let mut lines = source.split(|c| {
    matches!(
      c,
      '\n' | '\r' | '\u{000b}' | '\u{000c}' | '\u{001c}'..='\u{001e}' | '\u{0085}' | '\u{2028}' | '\u{2029}'
    )
  });
  if lines.next().is_none_or(|line| line.trim() != "---") {
    return Err(Error::Invalid {
      message: "missing YAML frontmatter opener",
    });
  }
  let mut found = None;
  let mut closed = false;
  for line in lines {
    if line == "---" {
      closed = true;
      break;
    }
    if let Some(value) = line.strip_prefix("always:") {
      if found.is_some() || !matches!(value.trim(), "true" | "false") {
        return Err(Error::Invalid {
          message: "frontmatter `always` must be one canonical `true` or `false` value",
        });
      }
      found = Some(value.trim() == "true");
    }
  }
  if !closed {
    return Err(Error::Invalid {
      message: "missing YAML frontmatter closer",
    });
  }
  Ok(found.unwrap_or(false))
}
fn collect(dir: &Path, files: &mut Vec<PathBuf>) -> Result<()> {
  for entry in fs::read_dir(dir).map_err(|source| io_error("cannot read rule directory", dir, source))? {
    let entry = entry.map_err(|source| io_error("cannot read rule directory", dir, source))?;
    let path = entry.path();
    let kind = entry
      .file_type()
      .map_err(|source| io_error("cannot inspect rule", &path, source))?;
    if kind.is_dir() {
      collect(&path, files)?;
    } else if path.extension().is_some_and(|e| e == "md") {
      files.push(path);
    }
  }
  Ok(())
}
fn files(library: &Path) -> Result<Vec<PathBuf>> {
  let mut files = Vec::new();
  for visibility in ["public", "internal", "private"] {
    let root = library.join(visibility).join("rules");
    if root.is_dir() {
      collect(&root, &mut files)?;
    }
  }
  files.sort();
  Ok(files)
}
fn inspect(
  args: &Args,
  library: &Path,
  encoding: &CoreBPE,
  stdout: &mut impl Write,
  stderr: &mut impl Write,
) -> Result<bool> {
  let mut selected = Vec::new();
  for path in files(library)? {
    let text = fs::read_to_string(&path).map_err(|source| io_error("cannot read UTF-8 rule source", &path, source))?;
    let active = always(&text).map_err(|error| {
      let _ = writeln!(stderr, "{}: {error}", path.display());
      error
    })?;
    if active {
      selected.push((path, text.len(), encoding.encode_ordinary(&text).len()));
    }
  }
  let bytes: usize = selected.iter().map(|(_, n, _)| n).sum();
  if bytes > args.max_bytes {
    let details = selected
      .iter()
      .map(|(p, n, _)| format!("{}: {n} bytes", p.display()))
      .collect::<Vec<_>>()
      .join(", ");
    let _ = writeln!(
      stderr,
      "always-on rules use {bytes} UTF-8 source bytes; maximum is {}. {details}",
      args.max_bytes
    );
    return Ok(false);
  }
  let tokens: usize = selected.iter().map(|(_, _, n)| n).sum();
  if tokens > args.max_tokens {
    let details = selected
      .iter()
      .map(|(p, _, n)| format!("{}: {n} tokens", p.display()))
      .collect::<Vec<_>>()
      .join(", ");
    let _ = writeln!(
      stderr,
      "always-on rules use {tokens} o200k_base tokens; maximum is {}. {details}",
      args.max_tokens
    );
    return Ok(false);
  }
  let _ = writeln!(
    stdout,
    "always-on rules: {bytes}/{} UTF-8 source bytes; {tokens}/{} o200k_base tokens",
    args.max_bytes, args.max_tokens
  );
  Ok(true)
}
pub fn run(stdout: &mut impl Write, stderr: &mut impl Write) -> ExitCode {
  let mut args = Args::parse();
  let library = match selected_library(args.library.take()) {
    Ok(path) => path,
    Err(error) => {
      let _ = writeln!(stderr, "{error}");
      return ExitCode::from(2);
    }
  };
  if args.max_bytes == 0 || args.max_tokens == 0 || !library.is_dir() {
    let _ = writeln!(stderr, "invalid budget or library root: {}", library.display());
    return ExitCode::from(2);
  }
  let encoding = match tokenizer() {
    Ok(value) => value,
    Err(error) => {
      let _ = writeln!(stderr, "rule token budget unavailable: {error}");
      return ExitCode::from(1);
    }
  };
  match inspect(&args, &library, &encoding, stdout, stderr) {
    Ok(true) => ExitCode::SUCCESS,
    Ok(false) => ExitCode::from(1),
    Err(error) => {
      let _ = writeln!(stderr, "{error}");
      ExitCode::from(1)
    }
  }
}

#[cfg(test)]
mod tests {
  use super::*;
  #[test]
  fn frontmatter_values() {
    assert!(always("---\nalways: true\n---\nbody\n").unwrap());
    assert!(!always("---\nalways: false\n---\n").unwrap());
    assert!(!always("---\ntitle: x\n---\n").unwrap());
    assert!(always("---\nalways: maybe\n---\n").is_err());
    assert!(always("---\nalways: true\nalways: true\n---\n").is_err());
    assert!(always("---\nalways: true\n").is_err());
    assert!(always("---\rtitle: test\u{0085}always: true\r---\r").unwrap());
  }
  #[test]
  fn tokenizer_uses_pinned_nix_cache() {
    let bpe = tokenizer().unwrap();
    assert_eq!(bpe.encode_ordinary("hello world").len(), 2);
    assert_eq!(bpe.encode_ordinary("<|endoftext|>").len(), 7);
    assert!(verify_hash(b"corrupt vocabulary", &HASH).is_err());
  }
}
