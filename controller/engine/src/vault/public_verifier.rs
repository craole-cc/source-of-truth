//! In-process port of `build/verify-public-archive.py` (public archive
//! verifier). The module preserves the Python verifier's CLI shape, output
//! phrasings, and fail-closed security posture while running inside the
//! engine instead of spawning a Python subprocess.
//!
//! Everything is driven through [`verifier_main`] so tests can inject a
//! cursor for stdin. Paths travel as raw bytes ([`Vec<u8>`]) to match the
//! verifier's arbitrary-Unicode path handling.

use {
  content::markdown_contract,
  sha2::{
    Digest as _,
    Sha256,
  },
  std::{
    collections::{
      BTreeMap,
      BTreeSet,
      HashMap,
      HashSet,
    },
    ffi::OsStr,
    io::Read,
    os::unix::{
      ffi::OsStrExt as _,
      fs::{
        FileTypeExt as _,
        MetadataExt as _,
      },
    },
    path::Path,
    process::{
      Child,
      Command,
      Stdio,
    },
    time::{
      Duration,
      Instant,
    },
  },
};

pub(crate) const CHUNK_BYTES: usize = 64 * 1024;
pub(crate) const DEFAULT_MAX_ENTRIES: u64 = 100_000;
pub(crate) const DEFAULT_MAX_FILE_BYTES: u64 = 256 * 1024 * 1024;
pub(crate) const DEFAULT_MAX_TOTAL_BYTES: u64 = 2 * 1024 * 1024 * 1024;
pub(crate) const DEFAULT_MAX_SHAPE_PATH_BYTES: u64 = 64 * 1024 * 1024;
pub(crate) const DEFAULT_TIMEOUT_SECONDS: f64 = 120.0;
pub(crate) const DEFAULT_MAX_MARKDOWN_CONTRACT_BYTES: u64 = 16 * 1024 * 1024;
pub(crate) const DEFAULT_MAX_MANIFEST_BYTES: u64 = 16 * 1024 * 1024;
pub(crate) const MAX_MANIFEST_BYTES: u64 = 32 * 1024 * 1024;
pub(crate) const MAX_MANIFEST_ENTRIES: u64 = 100_000;
pub(crate) const MAX_PATH_BYTES: usize = 32 * 1024;
pub(crate) const MAX_DEPTH: usize = 128;
pub(crate) const MANIFEST_SCHEMA: &str = "sot-public-tree-manifest-v1";

// ===== errors =====

#[derive(Debug)]
pub(crate) struct VerifyError(pub String);

pub(crate) type Result<T> = std::result::Result<T, VerifyError>;

pub(crate) fn fail<T>(message: impl Into<String>) -> Result<T> {
  Err(VerifyError(message.into()))
}

impl std::fmt::Display for VerifyError {
  fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    formatter.write_str(&self.0)
  }
}

// ===== time =====

pub(crate) struct Deadline {
  instant: Instant,
  seconds: f64,
}

impl Deadline {
  pub(crate) fn new(seconds: f64) -> Self {
    Self {
      instant: Instant::now(),
      seconds,
    }
  }

  pub(crate) fn remaining(&self) -> Result<f64> {
    let left = self.seconds - self.instant.elapsed().as_secs_f64();
    if left <= 0.0 {
      return fail("public archive verification exceeded its time limit");
    }
    Ok(left)
  }
}

pub(crate) fn remaining(deadline: &Deadline) -> Result<f64> {
  deadline.remaining()
}

// ===== SHA-1 (git object hashing; sha2 provides SHA-256) =====

pub(crate) struct Sha1 {
  state: [u32; 5],
  buffer: [u8; 64],
  buffered: usize,
  length: u64,
}

impl Sha1 {
  pub(crate) fn new() -> Self {
    Self {
      state: [0x67452301, 0xefcdab89, 0x98badcfe, 0x10325476, 0xc3d2e1f0],
      buffer: [0; 64],
      buffered: 0,
      length: 0,
    }
  }

  pub(crate) fn update(&mut self, mut data: &[u8]) {
    self.length = self
      .length
      .wrapping_add(u64::try_from(data.len()).expect("sha1 input length"));
    if self.buffered > 0 {
      let take = (64 - self.buffered).min(data.len());
      self.buffer[self.buffered..self.buffered + take].copy_from_slice(&data[..take]);
      self.buffered += take;
      data = &data[take..];
      if self.buffered == 64 {
        let block = self.buffer;
        self.compress(&block);
        self.buffered = 0;
      }
    }
    while data.len() >= 64 {
      let mut block = [0u8; 64];
      block.copy_from_slice(&data[..64]);
      self.compress(&block);
      data = &data[64..];
    }
    if !data.is_empty() {
      self.buffer[..data.len()].copy_from_slice(data);
      self.buffered = data.len();
    }
  }

  pub(crate) fn finish(mut self) -> [u8; 20] {
    let bit_length = self.length.wrapping_mul(8);
    self.update(&[0x80]);
    self.length = self.length.wrapping_sub(1);
    while self.buffered != 56 {
      self.update(&[0]);
      self.length = self.length.wrapping_sub(1);
    }
    let mut tail = [0u8; 8];
    tail.copy_from_slice(&bit_length.to_be_bytes());
    self.update(&tail);
    let mut out = [0u8; 20];
    for (index, word) in self.state.iter().enumerate() {
      out[index * 4..index * 4 + 4].copy_from_slice(&word.to_be_bytes());
    }
    out
  }

  fn compress(&mut self, block: &[u8; 64]) {
    let mut words = [0u32; 80];
    for index in 0..16 {
      words[index] = u32::from_be_bytes([
        block[index * 4],
        block[index * 4 + 1],
        block[index * 4 + 2],
        block[index * 4 + 3],
      ]);
    }
    for index in 16..80 {
      words[index] =
        (words[index - 3] ^ words[index - 8] ^ words[index - 14] ^ words[index - 16]).rotate_left(1);
    }
    let [mut a, mut b, mut c, mut d, mut e] = self.state;
    for (index, word) in words.iter().enumerate() {
      let (function, constant) = match index {
        0..=19 => ((b & c) | ((!b) & d), 0x5a827999),
        20..=39 => (b ^ c ^ d, 0x6ed9eba1),
        40..=59 => ((b & c) | (b & d) | (c & d), 0x8f1bbcdc),
        _ => (b ^ c ^ d, 0xca62c1d6),
      };
      let temp = a
        .rotate_left(5)
        .wrapping_add(function)
        .wrapping_add(e)
        .wrapping_add(constant)
        .wrapping_add(*word);
      e = d;
      d = c;
      c = b.rotate_left(30);
      b = a;
      a = temp;
    }
    self.state[0] = self.state[0].wrapping_add(a);
    self.state[1] = self.state[1].wrapping_add(b);
    self.state[2] = self.state[2].wrapping_add(c);
    self.state[3] = self.state[3].wrapping_add(d);
    self.state[4] = self.state[4].wrapping_add(e);
  }
}

pub(crate) fn hex_encode(bytes: &[u8]) -> String {
  let mut out = String::with_capacity(bytes.len() * 2);
  for byte in bytes {
    out.push_str(&format!("{byte:02x}"));
  }
  out
}

/// Git blob object id (`sha1("blob {size}\0" + bytes)`) and SHA-256 of the
/// same envelope, as lowercase hex.
pub(crate) fn hash_blob(data: &[u8]) -> (String, String) {
  let mut envelope = format!("blob {}\0", data.len()).into_bytes();
  envelope.extend_from_slice(data);
  let mut sha1 = Sha1::new();
  sha1.update(&envelope);
  let sha1_hex = hex_encode(&sha1.finish());
  let sha256_hex = hex_encode(&Sha256::digest(&envelope));
  (sha1_hex, sha256_hex)
}

// ===== canonical JSON (Python json.dumps(ensure_ascii=True, sort_keys=True,
// separators=(",", ":")) + "\n", plus a strict bounded parser) =====

#[derive(Debug, Clone, PartialEq)]
pub(crate) enum Json {
  Null,
  Bool(bool),
  Int(i64),
  Str(String),
  Array(Vec<Json>),
  Object(BTreeMap<String, Json>),
}

impl Json {
  pub(crate) fn as_str(&self) -> Option<&str> {
    match self {
      Json::Str(value) => Some(value),
      _ => None,
    }
  }

  pub(crate) fn as_array(&self) -> Option<&Vec<Json>> {
    match self {
      Json::Array(items) => Some(items),
      _ => None,
    }
  }

  pub(crate) fn as_object(&self) -> Option<&BTreeMap<String, Json>> {
    match self {
      Json::Object(entries) => Some(entries),
      _ => None,
    }
  }

  pub(crate) fn is_float_like(&self) -> bool {
    matches!(self, Json::Int(_)) && false
  }
}

pub(crate) fn ensure_ascii_string(value: &str) -> String {
  let mut out = String::with_capacity(value.len() + 2);
  out.push('"');
  for character in value.chars() {
    match character {
      '"' => out.push_str("\\\""),
      '\\' => out.push_str("\\\\"),
      '\u{8}' => out.push_str("\\b"),
      '\u{c}' => out.push_str("\\f"),
      '\n' => out.push_str("\\n"),
      '\r' => out.push_str("\\r"),
      '\t' => out.push_str("\\t"),
      character if (character as u32) < 0x20 || (character as u32) > 0x7f => {
        let code = character as u32;
        if code > 0xffff {
          let adjusted = code - 0x10000;
          out.push_str(&format!(
            "\\u{:04x}\\u{:04x}",
            0xd800 + (adjusted >> 10),
            0xdc00 + (adjusted & 0x3ff)
          ));
        } else {
          out.push_str(&format!("\\u{code:04x}"));
        }
      }
      character => out.push(character),
    }
  }
  out.push('"');
  out
}

pub(crate) fn canonical_json(value: &Json) -> String {
  let mut out = String::new();
  match value {
    Json::Null => out.push_str("null"),
    Json::Bool(true) => out.push_str("true"),
    Json::Bool(false) => out.push_str("false"),
    Json::Int(number) => out.push_str(&number.to_string()),
    Json::Str(text) => out.push_str(&ensure_ascii_string(text)),
    Json::Array(items) => {
      out.push('[');
      for (index, item) in items.iter().enumerate() {
        if index > 0 {
          out.push(',');
        }
        out.push_str(&canonical_json(item));
      }
      out.push(']');
    }
    Json::Object(entries) => {
      out.push('{');
      for (index, (key, item)) in entries.iter().enumerate() {
        if index > 0 {
          out.push(',');
        }
        out.push_str(&ensure_ascii_string(key));
        out.push(':');
        out.push_str(&canonical_json(item));
      }
      out.push('}');
    }
  }
  out
}

/// Python's canonical JSON form: the compact serialization plus one newline.
///
/// This — not [`canonical_json`] — is the manifest digest scope: the retired
/// Python verifier's `canonical_json` appended the newline and the manifest
/// sha256 covered it, so this function is what keeps the Rust verifier
/// byte-compatible with the stager (`public_manifest`) and with every
/// manifest the Python verifier ever wrote.
pub(crate) fn canonical_json_document(value: &Json) -> String {
  let mut out = canonical_json(value);
  out.push('\n');
  out
}

pub(crate) fn parse_json_strict(data: &[u8]) -> Result<Json> {
  let text = match std::str::from_utf8(data) {
    Ok(text) => text,
    Err(error) => {
      return fail(format!(
        "manifest is not valid bounded JSON: {error}"
      ))
    }
  };
  let mut parser = JsonParser {
    bytes: text.as_bytes(),
    position: 0,
  };
  parser.skip_whitespace();
  let value = parser.parse_value()?;
  parser.skip_whitespace();
  if parser.position != parser.bytes.len() {
    return fail("manifest is not valid bounded JSON: trailing data");
  }
  Ok(value)
}

struct JsonParser<'a> {
  bytes: &'a [u8],
  position: usize,
}

impl JsonParser<'_> {
  fn peek(&self) -> Option<u8> {
    self.bytes.get(self.position).copied()
  }

  fn skip_whitespace(&mut self) {
    while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
      self.position += 1;
    }
  }

  fn expect(&mut self, byte: u8) -> Result<()> {
    if self.peek() == Some(byte) {
      self.position += 1;
      Ok(())
    } else {
      fail("manifest is not valid bounded JSON: unexpected character")
    }
  }

  fn parse_value(&mut self) -> Result<Json> {
    match self.peek() {
      Some(b'{') => self.parse_object(),
      Some(b'[') => self.parse_array(),
      Some(b'"') => Ok(Json::Str(self.parse_string()?)),
      Some(b't') => {
        self.parse_literal("true")?;
        Ok(Json::Bool(true))
      }
      Some(b'f') => {
        self.parse_literal("false")?;
        Ok(Json::Bool(false))
      }
      Some(b'n') => {
        self.parse_literal("null")?;
        Ok(Json::Null)
      }
      Some(byte) if byte == b'-' || byte.is_ascii_digit() => self.parse_number(),
      _ => fail("manifest is not valid bounded JSON: unexpected character"),
    }
  }

  fn parse_literal(&mut self, literal: &str) -> Result<()> {
    if self.bytes[self.position..].starts_with(literal.as_bytes()) {
      self.position += literal.len();
      Ok(())
    } else {
      fail("manifest is not valid bounded JSON: unexpected character")
    }
  }

  fn parse_number(&mut self) -> Result<Json> {
    let start = self.position;
    if self.peek() == Some(b'-') {
      self.position += 1;
    }
    let mut digits = 0usize;
    while matches!(self.peek(), Some(byte) if byte.is_ascii_digit()) {
      self.position += 1;
      digits += 1;
    }
    let mut float = false;
    if self.peek() == Some(b'.') {
      float = true;
      self.position += 1;
      while matches!(self.peek(), Some(byte) if byte.is_ascii_digit()) {
        self.position += 1;
      }
    }
    if matches!(self.peek(), Some(b'e' | b'E')) {
      float = true;
      self.position += 1;
      if matches!(self.peek(), Some(b'+' | b'-')) {
        self.position += 1;
      }
      while matches!(self.peek(), Some(byte) if byte.is_ascii_digit()) {
        self.position += 1;
      }
    }
    if digits == 0 {
      return fail("manifest is not valid bounded JSON: invalid number");
    }
    let text = std::str::from_utf8(&self.bytes[start..self.position])
      .map_err(|error| VerifyError(format!("manifest is not valid bounded JSON: {error}")))?;
    if float {
      // Python's json accepts floats; the canonical round-trip check rejects
      // any document whose float re-serialization differs, so surface floats
      // as a structural rejection like the manifest entry validator does.
      return fail("manifest contains a non-JSON numeric value");
    }
    match text.parse::<i64>() {
      Ok(number) => Ok(Json::Int(number)),
      Err(error) => fail(format!("manifest is not valid bounded JSON: {error}")),
    }
  }

  fn parse_string(&mut self) -> Result<String> {
    self.expect(b'"')?;
    let mut out = String::new();
    loop {
      match self.peek() {
        None => return fail("manifest is not valid bounded JSON: unterminated string"),
        Some(b'"') => {
          self.position += 1;
          return Ok(out);
        }
        Some(b'\\') => {
          self.position += 1;
          match self.peek() {
            Some(b'"') => {
              out.push('"');
              self.position += 1;
            }
            Some(b'\\') => {
              out.push('\\');
              self.position += 1;
            }
            Some(b'/') => {
              out.push('/');
              self.position += 1;
            }
            Some(b'b') => {
              out.push('\u{8}');
              self.position += 1;
            }
            Some(b'f') => {
              out.push('\u{c}');
              self.position += 1;
            }
            Some(b'n') => {
              out.push('\n');
              self.position += 1;
            }
            Some(b'r') => {
              out.push('\r');
              self.position += 1;
            }
            Some(b't') => {
              out.push('\t');
              self.position += 1;
            }
            Some(b'u') => {
              self.position += 1;
              let code = self.parse_hex4()?;
              if (0xd800..=0xdbff).contains(&code) {
                // surrogate pair
                if self.peek() == Some(b'\\') {
                  self.position += 1;
                  self.expect(b'u')?;
                  let low = self.parse_hex4()?;
                  if !(0xdc00..=0xdfff).contains(&low) {
                    return fail(
                      "manifest is not valid bounded JSON: invalid surrogate pair",
                    );
                  }
                  let combined =
                    0x10000 + ((code - 0xd800) << 10) + (low - 0xdc00);
                  out.push(char::from_u32(combined).ok_or_else(|| {
                    VerifyError(
                      "manifest is not valid bounded JSON: invalid surrogate pair"
                        .to_string(),
                    )
                  })?);
                } else {
                  return fail(
                    "manifest is not valid bounded JSON: invalid surrogate pair",
                  );
                }
              } else if (0xdc00..=0xdfff).contains(&code) {
                return fail(
                  "manifest is not valid bounded JSON: invalid surrogate pair",
                );
              } else {
                out.push(char::from_u32(code).ok_or_else(|| {
                  VerifyError(
                    "manifest is not valid bounded JSON: invalid unicode escape"
                      .to_string(),
                  )
                })?);
              }
            }
            _ => {
              return fail("manifest is not valid bounded JSON: invalid escape")
            }
          }
        }
        Some(byte) if byte < 0x20 => {
          return fail("manifest is not valid bounded JSON: control character")
        }
        Some(_) => {
          // decode one UTF-8 scalar directly from the byte slice
          let start = self.position;
          let length = utf8_length(self.bytes[self.position]);
          if start + length > self.bytes.len() {
            return fail("manifest is not valid bounded JSON: invalid utf-8");
          }
          let chunk = &self.bytes[start..start + length];
          let text = std::str::from_utf8(chunk)
            .map_err(|error| VerifyError(format!("manifest is not valid bounded JSON: {error}")))?;
          out.push_str(text);
          self.position += length;
        }
      }
    }
  }

  fn parse_hex4(&mut self) -> Result<u32> {
    if self.position + 4 > self.bytes.len() {
      return fail("manifest is not valid bounded JSON: invalid unicode escape");
    }
    let text = std::str::from_utf8(&self.bytes[self.position..self.position + 4])
      .map_err(|error| VerifyError(format!("manifest is not valid bounded JSON: {error}")))?;
    let code = u32::from_str_radix(text, 16)
      .map_err(|error| VerifyError(format!("manifest is not valid bounded JSON: {error}")))?;
    self.position += 4;
    Ok(code)
  }

  fn parse_array(&mut self) -> Result<Json> {
    self.expect(b'[')?;
    let mut items = Vec::new();
    self.skip_whitespace();
    if self.peek() == Some(b']') {
      self.position += 1;
      return Ok(Json::Array(items));
    }
    loop {
      self.skip_whitespace();
      items.push(self.parse_value()?);
      self.skip_whitespace();
      match self.peek() {
        Some(b',') => self.position += 1,
        Some(b']') => {
          self.position += 1;
          return Ok(Json::Array(items));
        }
        _ => return fail("manifest is not valid bounded JSON: expected , or ]"),
      }
    }
  }

  fn parse_object(&mut self) -> Result<Json> {
    self.expect(b'{')?;
    let mut entries: BTreeMap<String, Json> = BTreeMap::new();
    self.skip_whitespace();
    if self.peek() == Some(b'}') {
      self.position += 1;
      return Ok(Json::Object(entries));
    }
    loop {
      self.skip_whitespace();
      let key = self.parse_string()?;
      if entries.contains_key(&key) {
        return fail("manifest contains a duplicate JSON key");
      }
      self.skip_whitespace();
      self.expect(b':')?;
      self.skip_whitespace();
      let value = self.parse_value()?;
      entries.insert(key, value);
      self.skip_whitespace();
      match self.peek() {
        Some(b',') => self.position += 1,
        Some(b'}') => {
          self.position += 1;
          return Ok(Json::Object(entries));
        }
        _ => return fail("manifest is not valid bounded JSON: expected , or }"),
      }
    }
  }
}

fn utf8_length(first: u8) -> usize {
  if first < 0x80 {
    1
  } else if first >> 5 == 0b110 {
    2
  } else if first >> 4 == 0b1110 {
    3
  } else {
    4
  }
}

// ===== git plumbing =====

// Full replacement environment for the verifier's `git` children. The
// in-process preparation runtime installs the scrubbed environment the
// historical Python verifier process was launched with (empty `HOME`, the
// pinned Git on `PATH`, no inherited variables); when unset, `git` children
// inherit the process environment like the Python verifier's
// `git_environment()` did.
thread_local! {
  static GIT_ENV_OVERLAY: std::cell::RefCell<Option<BTreeMap<String, String>>> =
    const { std::cell::RefCell::new(None) };
}

/// Install a full `git` child environment for this thread. Returns the
/// previous overlay so callers can restore it.
pub(crate) fn set_git_environment_overlay(
  environment: Option<BTreeMap<String, String>>,
) -> Option<BTreeMap<String, String>> {
  GIT_ENV_OVERLAY.with(|slot| slot.replace(environment))
}

pub(crate) fn git_environment(command: &mut Command) {
  if let Some(environment) = GIT_ENV_OVERLAY.with(|slot| slot.borrow().clone()) {
    command.env_clear();
    for (key, value) in environment {
      command.env(key, value);
    }
  }
  command.env_remove("GIT_DIR");
  command.env_remove("GIT_WORK_TREE");
  command.env_remove("GIT_INDEX_FILE");
  command.env_remove("GIT_COMMON_DIR");
  command.env_remove("GIT_OBJECT_DIRECTORY");
  command.env_remove("GIT_ALTERNATE_OBJECT_DIRECTORIES");
  command.env_remove("GIT_PREFIX");
  command.env("GIT_TERMINAL_PROMPT", "0");
  command.env("GIT_NO_REPLACE_OBJECTS", "1");
  command.env("GIT_NO_LAZY_FETCH", "1");
  command.env("GIT_ALLOW_PROTOCOL", "");
}

fn wait_with_deadline(child: &mut Child, deadline: &Deadline, what: &str) -> Result<()> {
  let limit = deadline.remaining()?;
  let started = Instant::now();
  loop {
    if child.try_wait().map_err(|error| {
      VerifyError(format!("Git verification command failed: {error}"))
    })?.is_some()
    {
      return Ok(());
    }
    if started.elapsed().as_secs_f64() >= limit {
      let _ = child.kill();
      let _ = child.wait();
      return match what {
        "tree listing" => fail("Git tree listing exceeded the verification time limit"),
        "selection helper" => fail("public selection helper exceeded the time limit"),
        _ => fail(format!(
          "Git exceeded the verification time limit: {what}"
        )),
      };
    }
    std::thread::sleep(Duration::from_millis(2));
  }
}

pub(crate) fn git_output(
  repository: &str,
  arguments: &[&str],
  deadline: &Deadline,
) -> Result<Vec<u8>> {
  let mut command = Command::new("git");
  command.arg("-C").arg(repository);
  command.args(arguments);
  git_environment(&mut command);
  command.stdout(Stdio::piped());
  command.stderr(Stdio::piped());
  let mut child = command
    .spawn()
    .map_err(|error| VerifyError(format!("Git verification command failed: {error}")))?;
  wait_with_deadline(&mut child, deadline, &arguments.join(" "))?;
  let output = child
    .wait_with_output()
    .map_err(|error| VerifyError(format!("Git verification command failed: {error}")))?;
  if !output.status.success() {
    let detail = String::from_utf8_lossy(&output.stderr).trim().to_string();
    return fail(format!("Git verification command failed: {detail}"));
  }
  let mut stdout = output.stdout;
  if stdout.last() == Some(&b'\n') {
    stdout.pop();
  }
  Ok(stdout)
}

pub(crate) fn git_path_output(output: Vec<u8>, label: &str) -> Result<Vec<u8>> {
  if output.contains(&b'\n')
    || output.contains(&b'\r')
    || (output.starts_with(b"\"") && output.ends_with(b"\"") && output.len() >= 2)
  {
    return fail(format!("Git returned ambiguous {label} path output"));
  }
  Ok(output)
}

// ===== path validation =====

pub(crate) fn relative_components(path: &[u8]) -> Result<Vec<Vec<u8>>> {
  if path.is_empty() || path.starts_with(b"/") || path.contains(&0) || path.len() > MAX_PATH_BYTES {
    return fail("Git tree contains an invalid or overlong relative path");
  }
  let components: Vec<Vec<u8>> = path
    .split(|byte| *byte == b'/')
    .map(<[u8]>::to_vec)
    .collect();
  if components
    .iter()
    .any(|component| component.is_empty() || component == b"." || component == b"..")
  {
    return fail("Git tree contains an unsafe path component");
  }
  if components.len() > MAX_DEPTH {
    return fail("Git tree path exceeds the depth limit");
  }
  Ok(components)
}

pub(crate) fn validate_vault_path(path: &str) -> Result<String> {
  if path.is_empty() || path == "." {
    return Ok(".".to_string());
  }
  let encoded = path.as_bytes();
  if encoded.starts_with(b"/") || encoded.contains(&0) {
    return fail("selected vault path must be repository-relative");
  }
  if encoded
    .split(|byte| *byte == b'/')
    .any(|component| component.is_empty() || component == b"." || component == b"..")
  {
    return fail("selected vault path contains an unsafe component");
  }
  Ok(path.to_string())
}

// ===== filesystem walks =====

fn directory_flags() -> rustix::fs::OFlags {
  rustix::fs::OFlags::RDONLY
    | rustix::fs::OFlags::DIRECTORY
    | rustix::fs::OFlags::NOFOLLOW
    | rustix::fs::OFlags::CLOEXEC
}

pub(crate) fn open_directory(path: &[u8]) -> Result<rustix::fd::OwnedFd> {
  if !path.starts_with(b"/") {
    return fail(format!(
      "snapshot root must be absolute: {}",
      String::from_utf8_lossy(path)
    ));
  }
  let root = std::fs::File::open("/").map_err(|error| {
    VerifyError(format!("could not open manifest output mount identity: {error}"))
  })?;
  let mut current = rustix::fd::OwnedFd::from(root);
  for component in path.split(|byte| *byte == b'/').filter(|part| !part.is_empty()) {
    current = open_relative(&current, component)?;
  }
  Ok(current)
}

pub(crate) fn open_relative(
  directory: &rustix::fd::OwnedFd,
  component: &[u8],
) -> Result<rustix::fd::OwnedFd> {
  use rustix::fs::Mode;
  let name = OsStr::from_bytes(component);
  match rustix::fs::openat(
    directory,
    name,
    directory_flags(),
    Mode::empty(),
  ) {
    Ok(fd) => Ok(rustix::fd::OwnedFd::from(fd)),
    Err(error) => fail(format!(
      "could not open manifest {}: {error}",
      String::from_utf8_lossy(component)
    )),
  }
}

pub(crate) fn open_relative_directory(
  root_fd: &rustix::fd::OwnedFd,
  components: &[Vec<u8>],
) -> Result<rustix::fd::OwnedFd> {
  let mut current = try_clone_fd(root_fd)?;
  for component in components {
    current = open_relative_no_message(&current, component)?;
  }
  Ok(current)
}

fn try_clone_fd(fd: &rustix::fd::OwnedFd) -> Result<rustix::fd::OwnedFd> {
  use rustix::fd::AsFd as _;
  let duplicated = rustix::io::dup(fd.as_fd())
    .map_err(|error| VerifyError(format!("could not open manifest output mount identity: {error}")))?;
  Ok(rustix::fd::OwnedFd::from(duplicated))
}

fn open_relative_no_message(
  directory: &rustix::fd::OwnedFd,
  component: &[u8],
) -> Result<rustix::fd::OwnedFd> {
  use rustix::fs::Mode;
  let name = OsStr::from_bytes(component);
  match rustix::fs::openat(directory, name, directory_flags(), Mode::empty()) {
    Ok(fd) => Ok(rustix::fd::OwnedFd::from(fd)),
    Err(error) => fail(format!("could not open manifest output: {error}")),
  }
}

fn fstat(fd: &rustix::fd::OwnedFd) -> Result<rustix::fs::Stat> {
  use rustix::fd::AsFd as _;
  rustix::fs::fstat(fd.as_fd())
    .map_err(|error| VerifyError(format!("could not open manifest output: {error}")))
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) struct StableStat {
  dev: u64,
  ino: u64,
  mode: u32,
  size: u64,
  mtime: i64,
  mtime_nsec: i64,
  ctime: i64,
  ctime_nsec: i64,
}

fn stable_stat(metadata: &rustix::fs::Stat) -> StableStat {
  StableStat {
    dev: metadata.st_dev,
    ino: metadata.st_ino,
    mode: metadata.st_mode,
    size: metadata.st_size as u64,
    mtime: metadata.st_mtime,
    mtime_nsec: metadata.st_mtime_nsec as i64,
    ctime: metadata.st_ctime,
    ctime_nsec: metadata.st_ctime_nsec as i64,
  }
}

fn mode_is_dir(mode: u32) -> bool {
  mode & 0o170000 == 0o040000
}

fn mode_is_file(mode: u32) -> bool {
  mode & 0o170000 == 0o100000
}

// ===== bounded file reading and hashing =====

pub(crate) struct Limits {
  pub(crate) entries: u64,
  pub(crate) total_bytes: u64,
  pub(crate) max_entries: u64,
  pub(crate) max_file_bytes: u64,
  pub(crate) max_total_bytes: u64,
  pub(crate) max_manifest_bytes: u64,
}

impl Limits {
  pub(crate) fn new(
    max_entries: u64,
    max_file_bytes: u64,
    max_total_bytes: u64,
    max_manifest_bytes: u64,
  ) -> Self {
    Self {
      entries: 0,
      total_bytes: 0,
      max_entries,
      max_file_bytes,
      max_total_bytes,
      max_manifest_bytes,
    }
  }
}

/// Lowercase hex hashes and byte size of one verified file.
pub(crate) struct FileHashes {
  pub(crate) size: u64,
  pub(crate) sha1: String,
  pub(crate) sha256: String,
}

/// One-pass bounded hashing with the git-blob envelope hashed first. The
/// blob size comes from the pre-read stat; a byte count that disagrees at
/// EOF is a concurrent-change failure.
pub(crate) fn hash_stream(
  fd: &rustix::fd::OwnedFd,
  label: &str,
  object_format: &str,
  limits: &mut Limits,
  counted: bool,
  limit_override: Option<u64>,
) -> Result<String> {
  use rustix::fd::AsFd as _;
  let before = stable_stat(&fstat(fd)?);
  let per_file = limit_override.unwrap_or(limits.max_file_bytes);
  if counted && before.size > per_file {
    return fail(format!("{label} exceeds the per-file byte limit"));
  }
  let envelope = format!("blob {}\0", before.size);
  let mut sha1 = Sha1::new();
  let mut sha256 = Sha256::new();
  if object_format == "sha1" {
    sha1.update(envelope.as_bytes());
  } else {
    sha256.update(envelope.as_bytes());
  }
  let mut size: u64 = 0;
  let mut buffer = vec![0u8; CHUNK_BYTES];
  loop {
    let read = rustix::io::read(fd.as_fd(), &mut buffer).map_err(|error| {
      VerifyError(format!("{label} changed or exceeded its byte limit while reading: {error}"))
    })?;
    if read == 0 {
      break;
    }
    size += read as u64;
    if counted {
      limits.total_bytes += read as u64;
      if limits.total_bytes > limits.max_total_bytes {
        return fail(format!("{label} trees exceed the total byte limit"));
      }
    }
    if counted && size > per_file {
      return fail(format!("{label} exceeds the per-file byte limit"));
    }
    if object_format == "sha1" {
      sha1.update(&buffer[..read]);
    } else {
      sha256.update(&buffer[..read]);
    }
  }
  let after = stable_stat(&fstat(fd)?);
  if before != after || size != before.size {
    return fail(format!("{label} changed while being verified"));
  }
  Ok(if object_format == "sha1" {
    hex_encode(&sha1.finish())
  } else {
    hex_encode(&sha256.finalize())
  })
}

// ===== git tree listing and synthesis =====

pub(crate) struct TreeRecord {
  pub(crate) mode: Vec<u8>,
  pub(crate) kind: Vec<u8>,
  pub(crate) object_id: Vec<u8>,
  pub(crate) path: Vec<u8>,
}

pub(crate) type RecordMap = BTreeMap<Vec<u8>, (Vec<u8>, Vec<u8>, Vec<u8>)>;

pub(crate) fn git_records(
  repository: &str,
  commit: &str,
  paths: &[Vec<u8>],
  deadline: &Deadline,
) -> Result<RecordMap> {
  let mut records: RecordMap = BTreeMap::new();
  for chunk in paths.chunks(512) {
    let mut arguments: Vec<String> = vec![
      "ls-tree".to_string(),
      "-z".to_string(),
      "--full-tree".to_string(),
      commit.to_string(),
      "--".to_string(),
    ];
    for path in chunk {
      arguments.push(format!(":(literal){}", String::from_utf8_lossy(path)));
    }
    let refs: Vec<&str> = arguments.iter().map(String::as_str).collect();
    let mut output = git_output(repository, &refs, deadline)?;
    if output.is_empty() {
      return fail("Git could not list the pinned public tree");
    }
    if output.last() == Some(&0) {
      output.pop();
    }
    for record in output.split(|byte| *byte == 0) {
      if record.is_empty() {
        continue;
      }
      let text = match std::str::from_utf8(record) {
        Ok(text) => text,
        Err(_) => return fail("Git returned a malformed tree entry"),
      };
      let Some(tab) = text.find('\t') else {
        return fail("Git returned a malformed tree entry");
      };
      let header = &text[..tab];
      let path = text[tab + 1..].as_bytes().to_vec();
      let parts: Vec<&str> = header.split(' ').collect();
      if parts.len() != 3 {
        return fail("Git returned a malformed tree entry");
      }
      if records.contains_key(&path) {
        return fail("Git returned a duplicate tree entry");
      }
      records.insert(
        path,
        (
          parts[0].as_bytes().to_vec(),
          parts[1].as_bytes().to_vec(),
          parts[2].as_bytes().to_vec(),
        ),
      );
    }
  }
  for path in paths {
    if !records.contains_key(path) {
      return fail(format!(
        "selected path is missing from the pinned commit: {}",
        String::from_utf8_lossy(path)
      ));
    }
  }
  Ok(records)
}

/// Synthesize the git tree id of the staged projection bottom-up (§2.3).
/// Entries are (staged path, mode, object id) for the selected blobs; the
/// returned map keys are directory prefixes, with b"" as the root tree.
pub(crate) fn selected_tree_id(
  repository: &str,
  entries: &[(Vec<u8>, Vec<u8>, Vec<u8>)],
  deadline: &Deadline,
) -> Result<BTreeMap<Vec<u8>, Vec<u8>>> {
  let mut files: BTreeMap<Vec<u8>, Vec<(Vec<u8>, Vec<u8>, Vec<u8>)>> = BTreeMap::new();
  let mut dirs: BTreeSet<Vec<u8>> = BTreeSet::new();
  dirs.insert(Vec::new());
  for (path, mode, object_id) in entries {
    let (parent, name) = match path.iter().rposition(|byte| *byte == b'/') {
      Some(index) => (path[..index].to_vec(), path[index + 1..].to_vec()),
      None => (Vec::new(), path.clone()),
    };
    files.entry(parent).or_default().push((name, mode.clone(), object_id.clone()));
    let parts: Vec<&[u8]> = path.split(|byte| *byte == b'/').collect();
    for index in 0..parts.len().saturating_sub(1) {
      let mut prefix = Vec::new();
      for part in &parts[..=index] {
        if !prefix.is_empty() {
          prefix.push(b'/');
        }
        prefix.extend_from_slice(part);
      }
      dirs.insert(prefix);
    }
  }
  let mut ordered: Vec<Vec<u8>> = dirs.iter().cloned().collect();
  ordered.sort_by(|left, right| {
    let depth = left.iter().filter(|byte| **byte == b'/').count();
    let other = right.iter().filter(|byte| **byte == b'/').count();
    other.cmp(&depth).then_with(|| right.cmp(left))
  });
  let mut tree_ids: BTreeMap<Vec<u8>, Vec<u8>> = BTreeMap::new();
  for directory in ordered {
    let mut records: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
    for (name, mode, object_id) in files.get(&directory).map(Vec::as_slice).unwrap_or_default() {
      let mut key = name.clone();
      key.push(0);
      records.push((
        key,
        format!(
          "{} blob {}\t{}",
          String::from_utf8_lossy(mode),
          String::from_utf8_lossy(object_id),
          String::from_utf8_lossy(name)
        )
        .into_bytes(),
      ));
    }
    for child in &dirs {
      if *child == directory {
        continue;
      }
      let (parent, name) = match child.iter().rposition(|byte| *byte == b'/') {
        Some(index) => (&child[..index], &child[index + 1..]),
        // A top-level child directory ("rules") has the root as its parent,
        // exactly like Python's `child.rpartition(b"/")` -> (b"", b"", child).
        None => (&child[..0], &child[..]),
      };
      if parent == directory.as_slice() {
        let mut key = name.to_vec();
        key.push(b'/');
        key.push(0);
        let id = tree_ids
          .get(child)
          .cloned()
          .ok_or_else(|| VerifyError("selected public tree could not be synthesized".to_string()))?;
        records.push((
          key,
          format!(
            "040000 tree {}\t{}",
            String::from_utf8_lossy(&id),
            String::from_utf8_lossy(name)
          )
          .into_bytes(),
        ));
      }
    }
    records.sort();
    let mut payload = Vec::new();
    for (_key, body) in &records {
      payload.extend_from_slice(body);
      payload.push(0);
    }
    let mut command = Command::new("git");
    command.arg("-C").arg(repository);
    command.args(["mktree", "-z"]);
    git_environment(&mut command);
    command.stdin(Stdio::piped());
    command.stdout(Stdio::piped());
    command.stderr(Stdio::piped());
    let mut child = command
      .spawn()
      .map_err(|error| VerifyError(format!("could not synthesize the public tree id: {error}")))?;
    {
      use std::io::Write as _;
      if let Some(stdin) = child.stdin.as_mut() {
        stdin.write_all(&payload).map_err(|error| {
          VerifyError(format!("could not synthesize the public tree id: {error}"))
        })?;
      }
    }
    drop(child.stdin.take());
    wait_with_deadline(&mut child, deadline, "mktree")?;
    let output = child
      .wait_with_output()
      .map_err(|error| VerifyError(format!("could not synthesize the public tree id: {error}")))?;
    if !output.status.success() {
      let detail = String::from_utf8_lossy(&output.stderr).trim().to_string();
      return fail(format!("could not synthesize the public tree id: {detail}"));
    }
    let mut id = output.stdout;
    if id.last() == Some(&b'\n') {
      id.pop();
    }
    if id.is_empty() {
      return fail("could not synthesize the public tree id");
    }
    tree_ids.insert(directory, id);
  }
  Ok(tree_ids)
}

pub(crate) fn parse_hex_oid(text: &str) -> Option<usize> {
  if !(40..=64).contains(&text.len())
    || text.len() % 2 != 0
    || !text.bytes().all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
  {
    return None;
  }
  Some(text.len())
}

// ===== extracted-tree walking =====

pub(crate) fn count_tree_entries(
  root_fd: &rustix::fd::OwnedFd,
  max_entries: u64,
  deadline: &Deadline,
) -> Result<(u64, u64)> {
  let mut file_count: u64 = 0;
  let mut entry_count: u64 = 1;
  let mut stack: Vec<(rustix::fd::OwnedFd, usize)> = Vec::new();
  let start = try_clone_fd(root_fd)?;
  stack.push((start, 1usize));
  while let Some((directory_fd, depth)) = stack.pop() {
    deadline.remaining()?;
    let mut entries = read_directory(&directory_fd)?;
    entries.sort();
    let mut children: Vec<(rustix::fd::OwnedFd, usize)> = Vec::new();
    for name in entries {
      deadline.remaining()?;
      let metadata = stat_at(&directory_fd, &name)?;
      entry_count += 1;
      if entry_count > max_entries {
        return fail("extracted public tree exceeds the entry limit");
      }
      if mode_is_dir(metadata.st_mode) {
        if depth >= MAX_DEPTH {
          return fail("extracted public tree exceeds the depth limit");
        }
        let child_fd = open_relative_no_message(&directory_fd, &name)?;
        children.push((child_fd, depth + 1));
      } else if mode_is_file(metadata.st_mode) && metadata.st_nlink == 1 {
        file_count += 1;
      } else {
        return fail(
          "extracted public tree contains a symlink, hard link, or non-regular entry",
        );
      }
    }
    for (child_fd, child_depth) in children {
      stack.push((child_fd, child_depth));
    }
    drop(directory_fd);
  }
  Ok((file_count, entry_count))
}

fn read_directory(directory_fd: &rustix::fd::OwnedFd) -> Result<Vec<Vec<u8>>> {
  use rustix::fd::AsFd as _;
  let mut names = Vec::new();
  let iterator = rustix::fs::Dir::read_from(directory_fd.as_fd())
    .map_err(|error| VerifyError(format!("could not open manifest output: {error}")))?;
  for entry in iterator {
    let entry = entry.map_err(|error| {
      VerifyError(format!("could not open manifest output: {error}"))
    })?;
    let name = entry.file_name().to_bytes().to_vec();
    if name == b"." || name == b".." {
      continue;
    }
    names.push(name);
  }
  Ok(names)
}

fn stat_at(directory_fd: &rustix::fd::OwnedFd, name: &[u8]) -> Result<rustix::fs::Stat> {
  use rustix::fd::AsFd as _;
  let path = OsStr::from_bytes(name);
  rustix::fs::statat(directory_fd.as_fd(), path, rustix::fs::AtFlags::SYMLINK_NOFOLLOW)
    .map_err(|error| VerifyError(format!("could not open manifest output: {error}")))
}

pub(crate) type Shape = BTreeSet<(Vec<u8>, Vec<u8>)>;

pub(crate) fn tree_shape(
  root: &[u8],
  max_entries: u64,
  path_budget: &mut u64,
  deadline: &Deadline,
) -> Result<Shape> {
  let root_fd = open_directory(root)?;
  let mut shape: Shape = BTreeSet::new();
  let mut stack: Vec<(rustix::fd::OwnedFd, Vec<u8>, usize)> = Vec::new();
  stack.push((try_clone_fd(&root_fd)?, Vec::new(), 0usize));
  while let Some((directory_fd, prefix, depth)) = stack.pop() {
    deadline.remaining()?;
    let mut entries = read_directory(&directory_fd)?;
    entries.sort();
    let mut children = Vec::new();
    for name in entries {
      deadline.remaining()?;
      let mut path = Vec::new();
      if !prefix.is_empty() {
        path.extend_from_slice(&prefix);
        path.push(b'/');
      }
      path.extend_from_slice(&name);
      relative_components(&path)?;
      if (path.len() as u64) > *path_budget {
        return fail("prepared public tree exceeds the aggregate path byte limit");
      }
      *path_budget -= path.len() as u64;
      let metadata = stat_at(&directory_fd, &name)?;
      if mode_is_dir(metadata.st_mode) {
        if depth >= MAX_DEPTH {
          return fail("prepared public tree exceeds the depth limit");
        }
        shape.insert((path.clone(), b"directory".to_vec()));
        if shape.len() as u64 > max_entries {
          return fail("prepared public tree exceeds the entry limit");
        }
        children.push((open_relative_no_message(&directory_fd, &name)?, path, depth + 1));
      } else if mode_is_file(metadata.st_mode) && metadata.st_nlink == 1 {
        shape.insert((path, b"file".to_vec()));
        if shape.len() as u64 > max_entries {
          return fail("prepared public tree exceeds the entry limit");
        }
      } else {
        return fail(
          "prepared public tree contains a symlink, hard link, or non-regular entry",
        );
      }
    }
    for child in children {
      stack.push(child);
    }
    drop(directory_fd);
  }
  Ok(shape)
}

// ===== manifest layer =====

pub(crate) type ManifestEntry = (Vec<u8>, Vec<u8>, Vec<u8>, Vec<u8>);

pub(crate) fn manifest_payload(
  commit: &str,
  vault_path: &str,
  object_format: &str,
  public_tree_id: &str,
  entries: &[ManifestEntry],
) -> Result<Json> {
  if entries.len() as u64 > MAX_MANIFEST_ENTRIES {
    return fail("public manifest exceeds the hard entry limit");
  }
  let mut entries = entries.to_vec();
  entries.sort_by(|left, right| left.0.cmp(&right.0));
  let mut json_entries = Vec::with_capacity(entries.len());
  for (path, mode, kind, object_id) in &entries {
    let path_base64 = base64_encode(path);
    json_entries.push(Json::Object(
      [
        (
          "path_base64".to_string(),
          Json::Str(path_base64),
        ),
        (
          "mode".to_string(),
          Json::Str(String::from_utf8_lossy(mode).into_owned()),
        ),
        (
          "kind".to_string(),
          Json::Str(String::from_utf8_lossy(kind).into_owned()),
        ),
        (
          "object_id".to_string(),
          Json::Str(String::from_utf8_lossy(object_id).into_owned()),
        ),
      ]
      .into_iter()
      .collect::<BTreeMap<String, Json>>(),
    ));
  }
  Ok(Json::Object(
    [
      ("schema".to_string(), Json::Str(MANIFEST_SCHEMA.to_string())),
      (
        "object_format".to_string(),
        Json::Str(object_format.to_string()),
      ),
      ("commit".to_string(), Json::Str(commit.to_string())),
      ("vault_path".to_string(), Json::Str(vault_path.to_string())),
      (
        "public_tree_id".to_string(),
        Json::Str(public_tree_id.to_string()),
      ),
      ("entries".to_string(), Json::Array(json_entries)),
    ]
    .into_iter()
    .collect(),
  ))
}

pub(crate) fn manifest_document(payload: &Json, max_bytes: u64) -> Result<Vec<u8>> {
  // The manifest sha256 covers the canonical payload INCLUDING its trailing
  // newline, exactly like `canonical_json` in the historical Python verifier and
  // the stager's public_manifest module.
  let digest = hex_encode(&Sha256::digest(canonical_json_document(payload).as_bytes()));
  let document = Json::Object(
    [
      ("payload".to_string(), payload.clone()),
      ("sha256".to_string(), Json::Str(digest)),
    ]
    .into_iter()
    .collect(),
  );
  let text = canonical_json_document(&document);
  if text.len() as u64 > max_bytes {
    return fail("public manifest exceeds the byte limit");
  }
  Ok(text.into_bytes())
}

pub(crate) fn parse_manifest(data: &[u8], max_bytes: u64, max_entries: u64) -> Result<Json> {
  if data.len() as u64 > max_bytes.min(MAX_MANIFEST_BYTES) {
    return fail("manifest exceeds the byte limit");
  }
  let entry_limit = max_entries.min(MAX_MANIFEST_ENTRIES);
  let mut structural_tokens: u64 = 0;
  let mut in_string = false;
  let mut escaped = false;
  for byte in data {
    if in_string {
      if escaped {
        escaped = false;
      } else if *byte == b'\\' {
        escaped = true;
      } else if *byte == b'"' {
        in_string = false;
      }
    } else if *byte == b'"' {
      in_string = true;
    } else if matches!(byte, b'{' | b'}' | b'[' | b']' | b',' | b':') {
      structural_tokens += 1;
      if structural_tokens > entry_limit * 16 + 64 {
        return fail("manifest exceeds the entry or value limit");
      }
    }
  }
  let path_key_count = data
    .windows(13)
    .filter(|window| *window == b"\"path_base64\"")
    .count() as u64;
  if path_key_count > entry_limit {
    return fail("manifest exceeds the entry limit");
  }
  let document = parse_json_strict(data)?;
  let Some(envelope) = document.as_object() else {
    return fail("manifest envelope has an invalid shape");
  };
  if envelope.len() != 2
    || !envelope.contains_key("payload")
    || !envelope.contains_key("sha256")
  {
    return fail("manifest envelope has an invalid shape");
  }
  let payload = &envelope["payload"];
  let digest = &envelope["sha256"];
  let (Some(payload_map), Some(digest_text)) = (payload.as_object(), digest.as_str()) else {
    return fail("manifest envelope has invalid fields");
  };
  if digest_text.len() != 64 {
    return fail("manifest envelope has invalid fields");
  }
  let payload_keys = [
    "schema",
    "object_format",
    "commit",
    "vault_path",
    "public_tree_id",
    "entries",
  ];
  if payload_map.len() != payload_keys.len()
    || !payload_keys.iter().all(|key| payload_map.contains_key(*key))
  {
    return fail("manifest payload has an invalid shape");
  }
  for name in ["schema", "object_format", "commit", "vault_path", "public_tree_id"] {
    if !matches!(payload_map.get(name), Some(Json::Str(_))) {
      return fail(format!("manifest {name} must be a string"));
    }
  }
  let Some(entries) = payload_map["entries"].as_array() else {
    return fail("manifest entries are invalid or exceed the entry limit");
  };
  if entries.len() as u64 > entry_limit {
    return fail("manifest entries are invalid or exceed the entry limit");
  }
  if !digest_text
    .bytes()
    .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
  {
    return fail("manifest digest is malformed");
  }
  let computed = hex_encode(&Sha256::digest(canonical_json_document(payload).as_bytes()));
  if computed != digest_text {
    return fail("manifest digest does not match its canonical payload");
  }
  if canonical_json_document(&document) != String::from_utf8_lossy(data) {
    return fail("manifest is not in canonical JSON form");
  }
  let mut previous_path: Option<Vec<u8>> = None;
  for entry in entries {
    let Some(entry_map) = entry.as_object() else {
      return fail("manifest entry has an invalid shape");
    };
    let entry_keys = ["path_base64", "mode", "kind", "object_id"];
    if entry_map.len() != entry_keys.len()
      || !entry_keys.iter().all(|key| entry_map.contains_key(*key))
    {
      return fail("manifest entry has an invalid shape");
    }
    if !entry_keys
      .iter()
      .all(|key| matches!(entry_map.get(*key), Some(Json::Str(_))))
    {
      return fail("manifest entry fields must be strings");
    }
    let path = match base64_decode(entry_map["path_base64"].as_str().unwrap_or_default()) {
      Ok(path) => path,
      Err(()) => return fail("manifest path is not valid base64"),
    };
    if base64_encode(&path) != entry_map["path_base64"].as_str().unwrap_or_default() {
      return fail("manifest path base64 is not canonical");
    }
    relative_components(&path)?;
    if let Some(previous) = &previous_path {
      if path.as_slice() <= previous.as_slice() {
        return fail("manifest entries are not uniquely sorted by raw path bytes");
      }
    }
    previous_path = Some(path);
  }
  Ok(document)
}

pub(crate) fn base64_encode(data: &[u8]) -> String {
  const ALPHABET: &[u8; 64] =
    b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
  let mut out = String::new();
  for chunk in data.chunks(3) {
    let b0 = chunk[0] as u32;
    let b1 = *chunk.get(1).unwrap_or(&0) as u32;
    let b2 = *chunk.get(2).unwrap_or(&0) as u32;
    let triple = (b0 << 16) | (b1 << 8) | b2;
    out.push(ALPHABET[(triple >> 18) as usize & 0x3f] as char);
    out.push(ALPHABET[(triple >> 12) as usize & 0x3f] as char);
    if chunk.len() > 1 {
      out.push(ALPHABET[(triple >> 6) as usize & 0x3f] as char);
    } else {
      out.push('=');
    }
    if chunk.len() > 2 {
      out.push(ALPHABET[triple as usize & 0x3f] as char);
    } else {
      out.push('=');
    }
  }
  out
}

pub(crate) fn base64_decode(text: &str) -> std::result::Result<Vec<u8>, ()> {
  fn value(byte: u8) -> std::result::Result<u8, ()> {
    match byte {
      b'A'..=b'Z' => Ok(byte - b'A'),
      b'a'..=b'z' => Ok(byte - b'a' + 26),
      b'0'..=b'9' => Ok(byte - b'0' + 52),
      b'+' => Ok(62),
      b'/' => Ok(63),
      _ => Err(()),
    }
  }
  if text.len() % 4 != 0 {
    return Err(());
  }
  let bytes = text.as_bytes();
  let mut out = Vec::with_capacity(text.len() / 4 * 3);
  for chunk in bytes.chunks(4) {
    let padding = chunk.iter().filter(|byte| **byte == b'=').count();
    if padding > 2 {
      return Err(());
    }
    if padding > 0 && chunk[3] != b'=' {
      return Err(());
    }
    if padding == 2 && chunk[2] != b'=' {
      return Err(());
    }
    let mut triple: u32 = 0;
    let mut seen = 0u32;
    for (index, byte) in chunk.iter().enumerate() {
      if *byte == b'=' {
        break;
      }
      let bits = value(*byte)?;
      triple = (triple << 6) | u32::from(bits);
      seen += 1;
      let _ = index;
    }
    match seen {
      4 => {
        out.push((triple >> 16) as u8);
        out.push((triple >> 8) as u8);
        out.push(triple as u8);
      }
      3 => {
        out.push((triple >> 10) as u8);
        out.push((triple >> 2) as u8);
      }
      2 => {
        out.push((triple >> 4) as u8);
      }
      _ => return Err(()),
    }
  }
  Ok(out)
}

// ===== manifest IO =====

pub(crate) fn read_manifest(path: &str, max_bytes: u64, deadline: &Deadline) -> Result<Vec<u8>> {
  let _ = deadline;
  let absolute = std::path::absolute(path).map_err(|error| {
    VerifyError(format!("could not open manifest {path}: {error}"))
  })?;
  let Some(parent) = absolute.parent() else {
    return fail("manifest path must name a file");
  };
  let Some(name) = absolute.file_name() else {
    return fail("manifest path must name a file");
  };
  if name.is_empty() || name == "." || name == ".." {
    return fail("manifest path must name a file");
  }
  let parent_fd = open_directory(parent.as_os_str().as_bytes())?;
  use rustix::fd::AsFd as _;
  let file_fd = match rustix::fs::openat(
    parent_fd.as_fd(),
    name,
    rustix::fs::OFlags::RDONLY
      | rustix::fs::OFlags::NOFOLLOW
      | rustix::fs::OFlags::CLOEXEC
      | rustix::fs::OFlags::NONBLOCK,
    rustix::fs::Mode::empty(),
  ) {
    Ok(fd) => rustix::fd::OwnedFd::from(fd),
    Err(error) => {
      return fail(format!(
        "could not open manifest {}: {error}",
        absolute.display()
      ))
    }
  };
  let metadata = fstat(&file_fd)?;
  if !mode_is_file(metadata.st_mode) || metadata.st_nlink != 1 {
    return fail("manifest must be a regular file without hard links");
  }
  if metadata.st_size < 0 || metadata.st_size as u64 > max_bytes {
    return fail("manifest exceeds the byte limit");
  }
  let mut data = Vec::new();
  let mut cursor = try_clone_fd(&file_fd)?;
  loop {
    let room = (max_bytes as usize + 1).saturating_sub(data.len()).min(CHUNK_BYTES);
    if room == 0 {
      return fail("manifest exceeds the byte limit");
    }
    let mut buffer = vec![0u8; room];
    let read = rustix::io::read(cursor.as_fd(), &mut buffer).map_err(|error| {
      VerifyError(format!("manifest changed or exceeded its byte limit while reading: {error}"))
    })?;
    if read == 0 {
      break;
    }
    data.extend_from_slice(&buffer[..read]);
    if data.len() as u64 > max_bytes {
      return fail("manifest exceeds the byte limit");
    }
  }
  let after = fstat(&file_fd)?;
  let before = stable_stat(&metadata);
  if data.len() as u64 != before.size || stable_stat(&after) != before {
    return fail("manifest changed while being read");
  }
  Ok(data)
}

pub(crate) fn write_manifest(path: &str, data: &[u8], protected: &ProtectedRoots) -> Result<()> {
  let absolute = std::path::absolute(path).map_err(|error| {
    VerifyError(format!("could not write manifest {path}: {error}"))
  })?;
  if absolute.file_name().is_none() {
    return fail("manifest path must name a file");
  }
  let Some(parent) = absolute.parent() else {
    return fail("manifest path must name a file");
  };
  let name = absolute.file_name().expect("checked").to_os_string();
  let parent_fd = open_directory(parent.as_os_str().as_bytes())?;
  ensure_output_parent_outside(&parent_fd, protected)?;
  use rustix::fd::AsFd as _;
  let file_fd = match rustix::fs::openat(
    parent_fd.as_fd(),
    &name,
    rustix::fs::OFlags::WRONLY
      | rustix::fs::OFlags::CREATE
      | rustix::fs::OFlags::EXCL
      | rustix::fs::OFlags::NOFOLLOW
      | rustix::fs::OFlags::CLOEXEC,
    rustix::fs::Mode::from_bits_truncate(0o600),
  ) {
    Ok(fd) => rustix::fd::OwnedFd::from(fd),
    Err(rustix::io::Errno::EXIST) => {
      return fail(format!(
        "manifest output already exists: {}",
        absolute.display()
      ))
    }
    Err(error) => {
      return fail(format!(
        "could not write manifest {}: {error}",
        absolute.display()
      ))
    }
  };
  let mut identity: Option<(u64, u64)> = None;
  let mut complete = false;
  let outcome = (|| -> Result<()> {
    let metadata = fstat(&file_fd)?;
    identity = Some((metadata.st_dev, metadata.st_ino));
    if !mode_is_file(metadata.st_mode) || metadata.st_nlink != 1 {
      return fail("new manifest output is not a regular file");
    }
    let mut written = 0usize;
    while written < data.len() {
      match rustix::io::write(file_fd.as_fd(), &data[written..]) {
        Ok(0) => return fail("manifest output could not be fully written"),
        Ok(count) => written += count,
        Err(error) => {
          return fail(format!(
            "could not write manifest {}: {error}",
            absolute.display()
          ))
        }
      }
    }
    rustix::fs::fsync(&file_fd).map_err(|error| {
      VerifyError(format!("could not write manifest {}: {error}", absolute.display()))
    })?;
    ensure_output_parent_outside(&parent_fd, protected)?;
    complete = true;
    Ok(())
  })();
  if !complete {
    if let Some((dev, ino)) = identity {
      let current = rustix::fs::statat(
        parent_fd.as_fd(),
        &name,
        rustix::fs::AtFlags::SYMLINK_NOFOLLOW,
      );
      if let Ok(stat) = current
        && (stat.st_dev, stat.st_ino) == (dev, ino)
      {
        let _ = rustix::fs::unlinkat(&parent_fd, &name, rustix::fs::AtFlags::empty());
      }
    }
  }
  outcome
}

pub(crate) struct ProtectedRoots {
  pub(crate) roots: Vec<Vec<u8>>,
}

/// Mount identity of an open directory. Tests may substitute a synthetic
/// mapping through [`set_directory_mount_id`]; production reads
/// `/proc/self/fdinfo/<fd>` (Linux, required).
pub(crate) fn directory_mount_id(fd: &rustix::fd::OwnedFd) -> Result<u64> {
  use rustix::fd::AsRawFd as _;
  if let Some(hook) = MOUNT_ID_HOOK.with(|hook| *hook.borrow()) {
    return hook(fd);
  }
  let path = format!("/proc/self/fdinfo/{}", fd.as_raw_fd());
  let text = std::fs::read_to_string(&path).map_err(|error| {
    VerifyError(format!(
      "could not establish manifest output mount identity: {error}"
    ))
  })?;
  for line in text.lines() {
    if let Some(rest) = line.strip_prefix("mnt_id:") {
      return rest.trim().parse::<u64>().map_err(|error| {
        VerifyError(format!(
          "could not establish manifest output mount identity: {error}"
        ))
      });
    }
  }
  fail("could not establish manifest output mount identity")
}

thread_local! {
  static MOUNT_ID_HOOK: std::cell::RefCell<
    Option<fn(&rustix::fd::OwnedFd) -> Result<u64>>,
  > = const { std::cell::RefCell::new(None) };
}

/// True when `path`'s ancestor chain to `/` shares one mount identity —
/// the placement requirement `ensure_output_parent_outside` enforces for
/// manifest outputs. Tests use this to pick fixture roots that can host
/// manifest writes on machines whose default temp dir is a separate mount
/// (for example tmpfs `/tmp`).
pub(crate) fn mount_uniform_ancestry(path: &[u8]) -> bool {
  let Ok(directory) = open_directory(path) else {
    return false;
  };
  ensure_output_parent_outside(
    &directory,
    &ProtectedRoots {
      roots: Vec::new(),
    },
  )
  .is_ok()
}

/// Install a synthetic mount-identity mapping for tests. Returns the prior
/// hook so callers can restore it.
pub(crate) fn set_directory_mount_id(
  hook: Option<fn(&rustix::fd::OwnedFd) -> Result<u64>>,
) -> Option<fn(&rustix::fd::OwnedFd) -> Result<u64>> {
  MOUNT_ID_HOOK.with(|slot| slot.replace(hook))
}

fn ensure_output_parent_outside(
  parent_fd: &rustix::fd::OwnedFd,
  protected: &ProtectedRoots,
) -> Result<()> {
  let output_mount = directory_mount_id(parent_fd)?;
  // Ancestors of the output parent must stay on one mount, and may not be
  // any protected root (repository, Git metadata, source, or mirror).
  let mut current = try_clone_fd(parent_fd)?;
  let mut protected_ids: HashSet<(u64, u64)> = HashSet::new();
  for root in &protected.roots {
    let resolved = std::fs::canonicalize(OsStr::from_bytes(root)).map_err(|error| {
      VerifyError(format!("could not open manifest output mount identity: {error}"))
    })?;
    let root_fd = open_directory(resolved.as_os_str().as_bytes())?;
    let metadata = fstat(&root_fd)?;
    protected_ids.insert((metadata.st_dev, metadata.st_ino));
  }
  loop {
    let metadata = fstat(&current)?;
    if protected_ids.contains(&(metadata.st_dev, metadata.st_ino)) {
      return fail("manifest output must be outside the repository, source, and mirror roots");
    }
    let current_mount_id = directory_mount_id(&current)?;
    let parent = open_relative_no_message(&current, b"..")?;
    let parent_metadata = fstat(&parent)?;
    if directory_mount_id(&parent)? != current_mount_id {
      return fail("manifest output ancestry crosses a mount boundary");
    }
    if parent_metadata.st_dev == metadata.st_dev && parent_metadata.st_ino == metadata.st_ino {
      break;
    }
    current = parent;
    let _ = output_mount;
  }
  Ok(())
}

pub(crate) fn verify_manifest(
  path: &str,
  expected: &Json,
  max_bytes: u64,
  max_entries: u64,
  deadline: &Deadline,
) -> Result<()> {
  let data = read_manifest(path, max_bytes.min(MAX_MANIFEST_BYTES), deadline)?;
  let parsed = parse_manifest(&data, max_bytes, max_entries)?;
  let parsed_payload = parsed.as_object().and_then(|map| map.get("payload"));
  if parsed_payload != Some(expected) {
    return fail("manifest does not match the trusted Git commit and complete public tree");
  }
  Ok(())
}

// ===== selection loading =====

/// One selected file: repository path paired with its area-stripped staged
/// path inside the `public/` tree.
pub(crate) type Selection = (Vec<u8>, Vec<u8>);

pub(crate) fn load_selections(
  repository: &str,
  commit: &str,
  vault_path: &str,
  public_paths: &Option<String>,
  deadline: &Deadline,
) -> Result<Vec<Selection>> {
  if let Some(path) = public_paths {
    let raw = std::fs::read(path).map_err(|error| {
      VerifyError(format!("could not open manifest {path}: {error}"))
    })?;
    let mut pairs = Vec::new();
    let mut repository_seen = HashSet::new();
    let mut staged_seen = HashSet::new();
    // The pathlist is NUL-delimited pairs: repository, staged, repository, staged...
    let fields: Vec<&[u8]> = raw
      .split(|byte| *byte == 0)
      .filter(|part| !part.is_empty())
      .collect();
    if fields.is_empty() || fields.len() % 2 != 0 {
      return fail("selection pathlist is malformed");
    }
    for pair in fields.chunks(2) {
      let (repository_path, staged_path) = (pair[0].to_vec(), pair[1].to_vec());
      relative_components(&repository_path)?;
      relative_components(&staged_path)?;
      if !repository_seen.insert(repository_path.clone()) {
        return fail("selection pathlist contains duplicate repository paths");
      }
      if !staged_seen.insert(staged_path.clone()) {
        return fail("selection pathlist contains duplicate staged paths");
      }
      pairs.push((repository_path, staged_path));
    }
    return Ok(pairs);
  }
  // In-process selection through the content crate (no cargo subprocess).
  let selection = content::projection::select(
    Path::new("git"),
    Path::new(repository),
    commit,
    vault_path,
    "public",
  )
  .map_err(|error| VerifyError(format!("public selection failed: {error}")))?;
  let pairs = selection
    .into_iter()
    .map(|item| (item.repository_path.into_bytes(), item.staged_path.into_bytes()))
    .collect();
  let _ = deadline;
  Ok(pairs)
}

// ===== root verification =====

pub(crate) struct RootReport {
  pub(crate) files: u64,
  pub(crate) entries: u64,
  pub(crate) public_tree_id: String,
}

pub(crate) fn verify_root(
  root: &[u8],
  repository: &str,
  commit: &str,
  vault_path: &str,
  object_format: &str,
  limits: &mut Limits,
  deadline: &Deadline,
  mut manifest_entries: Option<&mut Vec<ManifestEntry>>,
  selections: &[(Vec<u8>, Vec<u8>)],
) -> Result<RootReport> {
  let _ = commit;
  let root_path = Path::new(OsStr::from_bytes(root));
  if !root_path.is_absolute() {
    return fail(format!("snapshot root must be absolute: {}", root_path.display()));
  }
  if object_format != "sha1" && object_format != "sha256" {
    return fail(format!("unsupported Git object format: {object_format}"));
  }
  let root_fd = open_directory(root)?;
  let names = read_directory(&root_fd)?;
  if names != vec![b"public".to_vec()] {
    return fail(format!(
      "{} must contain only the public/ directory",
      root_path.display()
    ));
  }
  let public_fd = open_relative_no_message(&root_fd, b"public")?;
  let _ = validate_vault_path(vault_path)?;
  if selections.is_empty() {
    return fail("the pinned commit has no selected public tree");
  }
  let mut repository_paths: Vec<Vec<u8>> = Vec::new();
  let mut staged_paths: Vec<Vec<u8>> = Vec::new();
  let mut seen_staged = HashSet::new();
  for (repository_path, staged_path) in selections {
    if !seen_staged.insert(staged_path.clone()) {
      return fail("selection pathlist contains duplicate staged paths");
    }
    repository_paths.push(repository_path.clone());
    staged_paths.push(staged_path.clone());
  }
  let records = git_records(repository, commit, &repository_paths, deadline)?;
  let mut parents: BTreeSet<Vec<u8>> = BTreeSet::new();
  for path in &staged_paths {
    if let Some(index) = path.iter().rposition(|byte| *byte == b'/') {
      parents.insert(path[..index].to_vec());
    }
  }
  let expected_files = selections.len() as u64;
  let expected_directories = 1 + parents.len() as u64;
  if expected_files + expected_directories > limits.max_entries {
    return fail("pinned public tree exceeds the entry limit");
  }
  let mut ordered_parents: Vec<&Vec<u8>> = parents.iter().collect();
  ordered_parents.sort_by_key(|parent| {
    (
      parent.iter().filter(|byte| **byte == b'/').count(),
      (*parent).clone(),
    )
  });
  for parent in &ordered_parents {
    let components = relative_components(parent)?;
    let directory = open_relative_directory(&public_fd, &components)?;
    drop(directory);
  }
  let mut manifest_estimated_bytes: u64 = 0;
  let mut tree_ids: BTreeMap<Vec<u8>, Vec<u8>> = BTreeMap::new();
  let mut collected: Vec<ManifestEntry> = Vec::new();
  let mut manifest_active = manifest_entries.is_some();
  if manifest_active {
    let synthesis_entries: Vec<(Vec<u8>, Vec<u8>, Vec<u8>)> = selections
      .iter()
      .map(|(repository_path, staged_path)| {
        let (mode, _kind, object_id) = records
          .get(repository_path)
          .cloned()
          .unwrap_or_default();
        (staged_path.clone(), mode, object_id)
      })
      .collect();
    tree_ids = selected_tree_id(repository, &synthesis_entries, deadline)?;
    for parent in &ordered_parents {
      let Some(directory_id) = tree_ids.get(*parent) else {
        return fail("selected public directory is missing from the synthesized tree");
      };
      limits.entries += 1;
      if limits.entries > limits.max_entries {
        return fail("pinned public tree exceeds the entry limit");
      }
      let (mode, kind) = (b"040000".to_vec(), b"tree".to_vec());
      manifest_estimated_bytes += (base64_encode(parent).len()
        + mode.len()
        + kind.len()
        + directory_id.len()
        + 64) as u64;
      if collected.len() as u64 >= MAX_MANIFEST_ENTRIES {
        return fail("public manifest exceeds the hard entry limit");
      }
      if manifest_estimated_bytes > limits.max_manifest_bytes {
        return fail("public manifest exceeds the byte limit");
      }
      collected.push(((*parent).clone(), mode, kind, directory_id.clone()));
    }
  }
  let mut ordered_selections: Vec<&(Vec<u8>, Vec<u8>)> = selections.iter().collect();
  ordered_selections.sort_by(|left, right| left.1.cmp(&right.1));
  for (repository_path, staged_path) in ordered_selections {
    deadline.remaining()?;
    let (mode, kind, object_id) = match records.get(repository_path) {
      Some(record) => record.clone(),
      None => {
        return fail(format!(
          "selected path is missing from the pinned commit: {}",
          String::from_utf8_lossy(repository_path)
        ))
      }
    };
    if kind != b"blob" || (mode != b"100644" && mode != b"100755") {
      return fail(format!(
        "pinned public tree contains unsupported Git mode {}",
        String::from_utf8_lossy(&mode)
      ));
    }
    limits.entries += 1;
    if limits.entries > limits.max_entries {
      return fail("pinned public tree exceeds the entry limit");
    }
    verify_file(
      &public_fd,
      staged_path,
      &mode,
      &object_id,
      object_format,
      limits,
      deadline,
    )?;
    if manifest_active {
      manifest_estimated_bytes += (base64_encode(staged_path).len()
        + mode.len()
        + kind.len()
        + object_id.len()
        + 64) as u64;
      if collected.len() as u64 >= MAX_MANIFEST_ENTRIES {
        return fail("public manifest exceeds the hard entry limit");
      }
      if manifest_estimated_bytes > limits.max_manifest_bytes {
        return fail("public manifest exceeds the byte limit");
      }
      collected.push((staged_path.clone(), mode, kind, object_id));
    }
  }
  let count_fd = open_relative_no_message(&root_fd, b"public")?;
  let (actual_files, actual_entries) = count_tree_entries(&count_fd, limits.max_entries, deadline)?;
  if actual_files != expected_files {
    return fail(format!("{} contains missing or extra files", root_path.display()));
  }
  if actual_entries != expected_files + expected_directories {
    return fail(format!(
      "{} contains missing or extra directories",
      root_path.display()
    ));
  }
  let public_tree_id = tree_ids.get(&Vec::new()).cloned();
  let public_tree_id = match (manifest_active, public_tree_id) {
    (true, None) => return fail("selected public tree could not be synthesized"),
    (_, id) => id.unwrap_or_default(),
  };
  if let Some(target) = manifest_entries.as_deref_mut() {
    target.extend(collected);
    manifest_active = false;
  }
  Ok(RootReport {
    files: expected_files,
    entries: actual_entries,
    public_tree_id: String::from_utf8_lossy(&public_tree_id).into_owned(),
  })
}

fn verify_file(
  public_fd: &rustix::fd::OwnedFd,
  path: &[u8],
  mode: &[u8],
  object_id: &[u8],
  object_format: &str,
  limits: &mut Limits,
  _deadline: &Deadline,
) -> Result<()> {
  let file_fd = open_relative_file(public_fd, path)?;
  let metadata = fstat(&file_fd)?;
  let executable = metadata.st_mode & 0o111 != 0;
  let git_executable = mode == b"100755";
  if executable != git_executable {
    return fail("extracted public file executable mode differs from its Git mode");
  }
  let digest = hash_stream(&file_fd, "extracted public file", object_format, limits, true, None)?;
  if digest.as_bytes() != object_id {
    return fail("extracted public file bytes differ from the pinned Git blob");
  }
  Ok(())
}

// ===== prepared-shape verification =====

fn is_markdown(path: &[u8]) -> bool {
  let lower: Vec<u8> = path
    .iter()
    .map(|byte| byte.to_ascii_lowercase())
    .collect();
  lower.ends_with(b".md") || lower.ends_with(b".markdown")
}

fn open_shape_file(root: &[u8], path: &[u8]) -> Result<rustix::fd::OwnedFd> {
  let components = relative_components(path)?;
  let root_fd = open_directory(root)?;
  let mut current = try_clone_fd(&root_fd)?;
  for component in &components[..components.len() - 1] {
    current = open_relative_no_message(&current, component)?;
  }
  open_relative_no_message(&current, &components[components.len() - 1])
}

pub(crate) fn verify_prepared_assets(
  source_root: &[u8],
  mirror_root: &[u8],
  shape: &Shape,
  limits: &mut Limits,
  deadline: &Deadline,
) -> Result<u64> {
  let source_fd = open_directory(source_root)?;
  let mirror_fd = open_directory(mirror_root)?;
  let mut count: u64 = 0;
  for (path, kind) in shape {
    deadline.remaining()?;
    if kind != b"file" || is_markdown(path) {
      continue;
    }
    let source_file = open_relative_file(&source_fd, path)?;
    let source_metadata = fstat(&source_file)?;
    let mirror_file = open_relative_file(&mirror_fd, path)?;
    let mirror_metadata = fstat(&mirror_file)?;
    for metadata in [&source_metadata, &mirror_metadata] {
      if metadata.st_size < 0 || metadata.st_size as u64 > limits.max_file_bytes {
        return fail("prepared asset exceeds the per-file byte limit");
      }
      limits.total_bytes += metadata.st_size as u64;
      if limits.total_bytes > limits.max_total_bytes {
        return fail("prepared assets exceed the total byte limit");
      }
    }
    if source_metadata.st_size != mirror_metadata.st_size {
      return fail("prepared non-Markdown file bytes differ from the pristine source");
    }
    let mut source_cursor = try_clone_fd(&source_file)?;
    let mut mirror_cursor = try_clone_fd(&mirror_file)?;
    loop {
      deadline.remaining()?;
      let original = read_chunk(&mut source_cursor, "prepared asset")?;
      let prepared = read_chunk(&mut mirror_cursor, "prepared asset")?;
      if original != prepared {
        return fail("prepared non-Markdown file bytes differ from the pristine source");
      }
      if original.is_empty() {
        break;
      }
    }
    for (fd, before) in [(&source_file, &source_metadata), (&mirror_file, &mirror_metadata)] {
      let after = fstat(fd)?;
      if stable_stat(&after) != stable_stat(before) {
        return fail("prepared asset changed while being verified");
      }
    }
    count += 1;
  }
  Ok(count)
}

fn read_chunk(fd: &mut rustix::fd::OwnedFd, label: &str) -> Result<Vec<u8>> {
  use rustix::fd::AsFd as _;
  let mut buffer = vec![0u8; CHUNK_BYTES];
  let read = rustix::io::read(fd.as_fd(), &mut buffer).map_err(|error| {
    VerifyError(format!("{label} changed or exceeded its byte limit while reading: {error}"))
  })?;
  buffer.truncate(read);
  Ok(buffer)
}

fn open_relative_file(root_fd: &rustix::fd::OwnedFd, path: &[u8]) -> Result<rustix::fd::OwnedFd> {
  let components = relative_components(path)?;
  let mut directory = try_clone_fd(root_fd)?;
  for component in &components[..components.len() - 1] {
    directory = open_relative_no_message(&directory, component)?;
  }
  use rustix::fd::AsFd as _;
  match rustix::fs::openat(
    directory.as_fd(),
    OsStr::from_bytes(&components[components.len() - 1]),
    rustix::fs::OFlags::RDONLY
      | rustix::fs::OFlags::NOFOLLOW
      | rustix::fs::OFlags::CLOEXEC
      | rustix::fs::OFlags::NONBLOCK,
    rustix::fs::Mode::empty(),
  ) {
    Ok(fd) => {
      let fd = rustix::fd::OwnedFd::from(fd);
      let metadata = fstat(&fd)?;
      if !mode_is_file(metadata.st_mode) || metadata.st_nlink != 1 {
        return fail("extracted public tree contains a non-regular file or hard link");
      }
      Ok(fd)
    }
    Err(error) => fail(error.to_string()),
  }
}

pub(crate) fn read_prepared_markdown(
  source_root: &[u8],
  mirror_root: &[u8],
  shape: &Shape,
  limits: &mut Limits,
  deadline: &Deadline,
  max_markdown_bytes: u64,
  project: &str,
) -> Result<u64> {
  let source_fd = open_directory(source_root)?;
  let mirror_fd = open_directory(mirror_root)?;
  let mut count: u64 = 0;
  let mut owners: BTreeMap<String, String> = BTreeMap::new();
  for (path, kind) in shape {
    deadline.remaining()?;
    if kind != b"file" || !is_markdown(path) {
      continue;
    }
    let source_file = open_relative_file(&source_fd, path)?;
    let source_metadata = fstat(&source_file)?;
    let mirror_file = open_relative_file(&mirror_fd, path)?;
    let mirror_metadata = fstat(&mirror_file)?;
    let source_raw = read_stable_file(
      &source_file,
      &source_metadata,
      "source Markdown",
      limits,
      deadline,
      max_markdown_bytes,
    )?;
    let prepared_raw = read_stable_file(
      &mirror_file,
      &mirror_metadata,
      "prepared Markdown",
      limits,
      deadline,
      max_markdown_bytes,
    )?;
    let relative_path = String::from_utf8_lossy(path).into_owned();
    let parts: Vec<&str> = relative_path.split('/').collect();
    if project == "sot-public" && parts.len() >= 4 && parts[0] == "public" && parts[1] == "skills" {
      if source_raw != prepared_raw {
        return fail(format!("prepared public bundle resource changed: {relative_path}"));
      }
      deadline.remaining()?;
      count += 1;
      continue;
    }
    if let Err(error) = markdown_contract::compare_markdown(
      &source_raw,
      &prepared_raw,
      &relative_path,
      project,
    )
    .and_then(|()| {
      markdown_contract::register_permalink(
        &mut owners,
        &relative_path,
        &source_raw,
        project,
      )
    }) {
      return fail(error.to_string());
    }
    deadline.remaining()?;
    count += 1;
  }
  Ok(count)
}

fn read_stable_file(
  fd: &rustix::fd::OwnedFd,
  metadata: &rustix::fs::Stat,
  label: &str,
  limits: &mut Limits,
  deadline: &Deadline,
  max_bytes: u64,
) -> Result<Vec<u8>> {
  let size = metadata.st_size;
  if size < 0 || size as u64 > limits.max_file_bytes {
    return fail(format!("{label} exceeds the per-file byte limit"));
  }
  if size as u64 > max_bytes {
    return fail(format!("{label} exceeds the Markdown contract byte limit"));
  }
  limits.total_bytes += size as u64;
  if limits.total_bytes > limits.max_total_bytes {
    return fail(format!("{label} trees exceed the total byte limit"));
  }
  let mut data: Vec<u8> = Vec::new();
  let mut cursor = try_clone_fd(fd)?;
  loop {
    deadline.remaining()?;
    let chunk = read_chunk(&mut cursor, label)?;
    if chunk.is_empty() {
      break;
    }
    data.extend_from_slice(&chunk);
    if data.len() as u64 > size as u64 || data.len() as u64 > max_bytes {
      return fail(format!("{label} changed or exceeded its byte limit while reading"));
    }
  }
  let after = fstat(fd)?;
  if data.len() as u64 != size as u64 || stable_stat(&after) != stable_stat(metadata) {
    return fail(format!("{label} changed while being verified"));
  }
  Ok(data)
}

// ===== served entry and batch verification =====

pub(crate) fn verify_served_entry(
  path: &[u8],
  data: &[u8],
  expected: &Json,
  max_file_bytes: u64,
) -> Result<()> {
  relative_components(path)?;
  if data.len() as u64 > max_file_bytes {
    return fail("served public entry exceeds the per-file byte limit");
  }
  let payload = expected
    .as_object()
    .and_then(|envelope| envelope.get("payload"))
    .or(if expected.as_object().map(|map| map.contains_key("entries")).unwrap_or(false) {
      Some(expected)
    } else {
      None
    });
  let Some(payload) = payload else {
    return fail("verified manifest entries are unavailable");
  };
  let payload = payload.as_object().ok_or_else(|| {
    VerifyError("verified manifest entries are unavailable".to_string())
  })?;
  let Some(entries) = payload.get("entries").and_then(Json::as_array) else {
    return fail("verified manifest entries are unavailable");
  };
  let encoded = base64_encode(path);
  let matches: Vec<&BTreeMap<String, Json>> = entries
    .iter()
    .filter_map(Json::as_object)
    .filter(|entry| entry.get("path_base64").and_then(Json::as_str) == Some(encoded.as_str()))
    .collect();
  if matches.len() != 1 {
    return fail("served path is not one unique entry in the verified public manifest");
  }
  let entry = matches[0];
  let kind = entry.get("kind").and_then(Json::as_str).unwrap_or_default();
  let mode = entry.get("mode").and_then(Json::as_str).unwrap_or_default();
  if kind != "blob" || (mode != "100644" && mode != "100755") {
    return fail("served path is not a regular file in the verified public manifest");
  }
  let object_format = payload
    .get("object_format")
    .and_then(Json::as_str)
    .unwrap_or_default();
  if object_format != "sha1" && object_format != "sha256" {
    return fail("verified manifest has an unsupported Git object format");
  }
  let digest = hash_blob_with(object_format, data);
  if digest != entry.get("object_id").and_then(Json::as_str).unwrap_or_default() {
    return fail("served public entry bytes differ from the pinned Git blob");
  }
  Ok(())
}

/// Git blob id of `data` under the repository's object format.
pub(crate) fn hash_blob_with(object_format: &str, data: &[u8]) -> String {
  let envelope = format!("blob {}\0", data.len());
  if object_format == "sha1" {
    let mut sha1 = Sha1::new();
    sha1.update(envelope.as_bytes());
    sha1.update(data);
    hex_encode(&sha1.finish())
  } else {
    let mut sha256 = Sha256::new();
    sha256.update(envelope.as_bytes());
    sha256.update(data);
    hex_encode(&sha256.finalize())
  }
}

pub(crate) fn parse_served_batch(raw: &[u8]) -> Result<Vec<(Vec<u8>, Vec<u8>)>> {
  if raw.len() > 24_000_000 {
    return fail("served public batch exceeds its encoded byte limit");
  }
  let mut structures: u64 = 0;
  let mut in_string = false;
  let mut escaped = false;
  for byte in raw {
    if in_string {
      if escaped {
        escaped = false;
      } else if *byte == b'\\' {
        escaped = true;
      } else if *byte == b'"' {
        in_string = false;
      }
    } else if *byte == b'"' {
      in_string = true;
    } else if matches!(byte, b'{' | b'}' | b'[' | b']' | b',' | b':') {
      structures += 1;
      if structures > 512 * 8 + 2 {
        return fail("served public batch exceeds its structural limit");
      }
    }
  }
  let document = parse_json_strict(raw).map_err(|error| {
    VerifyError(format!("served public batch is invalid JSON: {}", error.0))
  })?;
  let Some(records) = document.as_array() else {
    return fail("served public batch exceeds its entry limit");
  };
  if records.len() > 512 {
    return fail("served public batch exceeds its entry limit");
  }
  let mut result = Vec::new();
  let mut seen: HashSet<Vec<u8>> = HashSet::new();
  let mut total: u64 = 0;
  for record in records {
    let Some(map) = record.as_object() else {
      return fail("served public batch contains an invalid record");
    };
    if map.len() != 2 || !map.contains_key("path") || !map.contains_key("data") {
      return fail("served public batch contains an invalid record");
    }
    let (Some(path_text), Some(data_text)) = (
      map.get("path").and_then(Json::as_str),
      map.get("data").and_then(Json::as_str),
    ) else {
      return fail("served public batch fields must be strings");
    };
    let path = path_text.as_bytes().to_vec();
    relative_components(&path)?;
    if path.len() > 1024 || !seen.insert(path.clone()) {
      return fail("served public batch contains a duplicate or oversized path");
    }
    let data = match base64_decode(data_text) {
      Ok(data) => data,
      Err(()) => return fail("served public batch contains invalid base64"),
    };
    if base64_encode(&data) != data_text {
      return fail("served public batch contains noncanonical base64");
    }
    total += data.len() as u64;
    if total > 16 * 1024 * 1024 {
      return fail("served public batch exceeds its decoded byte limit");
    }
    result.push((path, data));
  }
  Ok(result)
}

pub(crate) fn verify_served_batch(
  batch: &[(Vec<u8>, Vec<u8>)],
  expected: &Json,
  max_file_bytes: u64,
  deadline: &Deadline,
  complete_prefixes: &[String],
) -> Result<()> {
  let payload = expected
    .as_object()
    .and_then(|envelope| envelope.get("payload"))
    .or(if expected.as_object().map(|map| map.contains_key("entries")).unwrap_or(false) {
      Some(expected)
    } else {
      None
    })
    .and_then(Json::as_object);
  let Some(payload) = payload else {
    return fail("verified manifest entries are unavailable");
  };
  let Some(entries) = payload.get("entries").and_then(Json::as_array) else {
    return fail("verified manifest entries are unavailable");
  };
  let mut by_path: BTreeMap<String, &BTreeMap<String, Json>> = BTreeMap::new();
  for entry in entries {
    if let Some(map) = entry.as_object() {
      if let Some(encoded) = map.get("path_base64").and_then(Json::as_str) {
        by_path.insert(encoded.to_string(), map);
      }
    }
  }
  for (path, data) in batch {
    deadline.remaining()?;
    let encoded = base64_encode(path);
    let entry = by_path.get(&encoded).copied();
    let single = match entry {
      Some(entry) => Json::Object(
        [
          ("entries".to_string(), Json::Array(vec![Json::Object(entry.clone())])),
          (
            "object_format".to_string(),
            payload
              .get("object_format")
              .cloned()
              .unwrap_or(Json::Str(String::new())),
          ),
        ]
        .into_iter()
        .collect(),
      ),
      None => Json::Object(
        [
          ("entries".to_string(), Json::Array(Vec::new())),
          (
            "object_format".to_string(),
            payload
              .get("object_format")
              .cloned()
              .unwrap_or(Json::Str(String::new())),
          ),
        ]
        .into_iter()
        .collect(),
      ),
    };
    verify_served_entry(path, data, &single, max_file_bytes)?;
  }
  let captured: BTreeSet<Vec<u8>> = batch.iter().map(|(path, _)| path.clone()).collect();
  for prefix in complete_prefixes {
    let raw_prefix = prefix.as_bytes().to_vec();
    if raw_prefix != b"@standalone-skills" {
      if !prefix.ends_with('/') || raw_prefix.len() > 1024 {
        return fail("served public inventory prefix is invalid");
      }
      relative_components(&raw_prefix[..raw_prefix.len() - 1])?;
      if !(raw_prefix == b"rules/" || raw_prefix.starts_with(b"skills/")) {
        return fail("served public inventory prefix is out of scope");
      }
    }
    let included = |path: &[u8]| -> bool {
      if raw_prefix == b"@standalone-skills" {
        let parts: Vec<&[u8]> = path.split(|byte| *byte == b'/').collect();
        return parts.len() == 2
          && parts[0] == b"skills"
          && (parts[1].ends_with(b".md") || parts[1].ends_with(b".markdown"));
      }
      if !path.starts_with(&raw_prefix) {
        return false;
      }
      if raw_prefix == b"rules/" {
        return path.ends_with(b".md");
      }
      if raw_prefix == b"skills/" {
        let parts: Vec<&[u8]> = path.split(|byte| *byte == b'/').collect();
        return parts.len() == 3 && parts[2] == b"SKILL.md";
      }
      true
    };
    let mut expected_set: BTreeSet<Vec<u8>> = BTreeSet::new();
    for (encoded, entry) in &by_path {
      if entry.get("kind").and_then(Json::as_str) != Some("blob") {
        continue;
      }
      let path = base64_decode(encoded)
        .map_err(|_| VerifyError("verified manifest contains an invalid path".to_string()))?;
      if included(&path) {
        expected_set.insert(path);
      }
    }
    let actual: BTreeSet<Vec<u8>> = captured
      .iter()
      .filter(|path| included(path))
      .cloned()
      .collect();
    if actual != expected_set {
      return fail("served public inventory differs from the pinned Git tree");
    }
  }
  Ok(())
}

// ===== CLI =====

#[derive(Debug)]
pub(crate) struct Args {
  pub(crate) repository: String,
  pub(crate) commit: String,
  pub(crate) vault_path: String,
  pub(crate) source_root: Vec<u8>,
  pub(crate) mirror_root: Vec<u8>,
  pub(crate) prepared_shape: bool,
  pub(crate) public_paths: Option<String>,
  pub(crate) prepared_project: String,
  pub(crate) manifest_out: Option<String>,
  pub(crate) verify_manifest: Option<String>,
  pub(crate) verify_entry: Option<Vec<u8>>,
  pub(crate) verify_entry_size: u64,
  pub(crate) verify_batch_size: u64,
  pub(crate) verify_complete_prefix: Vec<String>,
  pub(crate) max_entries: u64,
  pub(crate) max_file_bytes: u64,
  pub(crate) max_total_bytes: u64,
  pub(crate) max_shape_path_bytes: u64,
  pub(crate) max_markdown_contract_bytes: u64,
  pub(crate) max_manifest_bytes: u64,
  pub(crate) timeout_seconds: f64,
}

pub(crate) fn parse_args(argv: &[String]) -> Result<Args> {
  let mut positional = Vec::new();
  let mut flags: BTreeMap<String, Vec<Option<String>>> = BTreeMap::new();
  let mut index = 0;
  while index < argv.len() {
    let argument = &argv[index];
    if let Some(name) = argument.strip_prefix("--") {
      let (key, inline) = match name.split_once('=') {
        Some((key, value)) => (key, Some(value.to_string())),
        None => (name, None),
      };
      let takes_value = !matches!(
        key,
        "prepared-shape"
      );
      if takes_value {
        let value = match inline {
          Some(value) => value,
          None => {
            index += 1;
            argv
              .get(index)
              .cloned()
              .ok_or_else(|| VerifyError(format!("--{key} requires a value")))?
          }
        };
        flags.entry(key.to_string()).or_default().push(Some(value));
      } else {
        flags.entry(key.to_string()).or_default().push(None);
      }
    } else {
      positional.push(argument.clone());
    }
    index += 1;
  }
  if positional.len() != 5 {
    return fail("expected repository, commit, vault_path, source_root, and mirror_root arguments");
  }
  fn one(flags: &BTreeMap<String, Vec<Option<String>>>, key: &str) -> Option<String> {
    flags
      .get(key)
      .and_then(|values| values.first())
      .and_then(|value| value.clone())
  }
  fn number<T: std::str::FromStr>(
    flags: &BTreeMap<String, Vec<Option<String>>>,
    key: &str,
    default: T,
  ) -> Result<T> {
    match one(flags, key) {
      None => Ok(default),
      Some(text) => text
        .parse::<T>()
        .map_err(|_| VerifyError(format!("--{key} requires a numeric value"))),
    }
  }
  let manifest_out = one(&flags, "manifest-out");
  let verify_manifest = one(&flags, "verify-manifest");
  if manifest_out.is_some() && verify_manifest.is_some() {
    return fail("--manifest-out and --verify-manifest are mutually exclusive");
  }
  let max_entries: u64 = number(&flags, "max-entries", DEFAULT_MAX_ENTRIES)?;
  let max_file_bytes: u64 = number(&flags, "max-file-bytes", DEFAULT_MAX_FILE_BYTES)?;
  let max_total_bytes: u64 = number(&flags, "max-total-bytes", DEFAULT_MAX_TOTAL_BYTES)?;
  let max_shape_path_bytes: u64 = number(
    &flags,
    "max-shape-path-bytes",
    DEFAULT_MAX_SHAPE_PATH_BYTES,
  )?;
  let max_markdown_contract_bytes: u64 = number(
    &flags,
    "max-markdown-contract-bytes",
    DEFAULT_MAX_MARKDOWN_CONTRACT_BYTES,
  )?;
  let max_manifest_bytes: u64 = number(
    &flags,
    "max-manifest-bytes",
    DEFAULT_MAX_MANIFEST_BYTES,
  )?;
  let timeout_seconds: f64 = number(&flags, "timeout-seconds", DEFAULT_TIMEOUT_SECONDS)?;
  if max_file_bytes == 0
    || max_total_bytes == 0
    || max_shape_path_bytes == 0
    || max_markdown_contract_bytes == 0
    || max_manifest_bytes == 0
    || max_entries == 0
    || timeout_seconds <= 0.0
  {
    return fail("verification limits must be positive");
  }
  if (manifest_out.is_some() || verify_manifest.is_some())
    && (max_manifest_bytes > MAX_MANIFEST_BYTES || max_entries > MAX_MANIFEST_ENTRIES)
  {
    return fail("manifest limits exceed the supported hard cap");
  }
  let prepared_project = one(&flags, "prepared-project").unwrap_or_else(|| "sot-fixtures".to_string());
  if prepared_project != "sot-fixtures" && prepared_project != "sot-public" {
    return fail("--prepared-project must be sot-fixtures or sot-public");
  }
  let mut verify_complete_prefix = Vec::new();
  if let Some(values) = flags.get("verify-complete-prefix") {
    for value in values {
      if let Some(value) = value {
        verify_complete_prefix.push(value.clone());
      }
    }
  }
  let verify_entry = one(&flags, "verify-entry").map(|value| value.into_bytes());
  let verify_entry_size: u64 = number(&flags, "verify-entry-size", 0)?;
  let verify_batch_size: u64 = number(&flags, "verify-batch-size", 0)?;
  if !verify_complete_prefix.is_empty() && (verify_batch_size == 0 || verify_complete_prefix.len() > 51) {
    return fail("inventory prefixes require a bounded batch and at most 51 prefixes");
  }
  let source_root = positional[3].clone().into_bytes();
  let mirror_root = positional[4].clone().into_bytes();
  if !Path::new(OsStr::from_bytes(&source_root)).is_absolute()
    || !Path::new(OsStr::from_bytes(&mirror_root)).is_absolute()
  {
    return fail("source and mirror roots must be absolute paths");
  }
  Ok(Args {
    repository: positional[0].clone(),
    commit: positional[1].clone(),
    vault_path: validate_vault_path(&positional[2])?,
    source_root,
    mirror_root,
    prepared_shape: flags.contains_key("prepared-shape"),
    public_paths: one(&flags, "public-paths"),
    prepared_project,
    manifest_out,
    verify_manifest,
    verify_entry,
    verify_entry_size,
    verify_batch_size,
    verify_complete_prefix,
    max_entries,
    max_file_bytes,
    max_total_bytes,
    max_shape_path_bytes,
    max_markdown_contract_bytes,
    max_manifest_bytes,
    timeout_seconds,
  })
}

pub(crate) fn run(args: &Args, stdin: &mut dyn Read) -> Result<()> {
  run_with(args, stdin, &mut std::io::stdout())
}

pub(crate) fn run_with(
  args: &Args,
  stdin: &mut dyn Read,
  out: &mut dyn std::io::Write,
) -> Result<()> {
  // Python run() validates the entry/batch shapes before any Git or
  // filesystem access so flag misuse fails with the flag's own message.
  if args.verify_entry.is_some() && args.verify_manifest.is_none() {
    return fail("--verify-entry requires --verify-manifest");
  }
  let deadline = Deadline::new(args.timeout_seconds);
  let repository = std::fs::canonicalize(&args.repository).map_err(|error| {
    VerifyError(format!("{}", error))
  })?;
  let repository = repository.to_string_lossy().into_owned();
  let object_format_raw = git_output(
    &repository,
    &["rev-parse", "--show-object-format"],
    &deadline,
  )?;
  let object_format = String::from_utf8_lossy(&object_format_raw).into_owned();
  let mut manifest_protected_roots = vec![
    repository.clone(),
    String::from_utf8_lossy(&args.source_root).into_owned(),
    String::from_utf8_lossy(&args.mirror_root).into_owned(),
  ];
  if args.manifest_out.is_some() {
    let worktree_root = git_output(&repository, &["rev-parse", "--show-toplevel"], &deadline)
      .map_err(|_| VerifyError("manifest output requires a non-bare Git work tree".to_string()))
      .and_then(|output| git_path_output(output, "work-tree root"))?;
    let git_dir = git_output(&repository, &["rev-parse", "--absolute-git-dir"], &deadline)
      .and_then(|output| git_path_output(output, "Git directory"))?;
    let common_dir = git_output(
      &repository,
      &["rev-parse", "--path-format=absolute", "--git-common-dir"],
      &deadline,
    )
    .and_then(|output| git_path_output(output, "Git common directory"))?;
    manifest_protected_roots.push(String::from_utf8_lossy(&worktree_root).into_owned());
    manifest_protected_roots.push(String::from_utf8_lossy(&git_dir).into_owned());
    manifest_protected_roots.push(String::from_utf8_lossy(&common_dir).into_owned());
  }
  if object_format != "sha1" && object_format != "sha256" {
    return fail(format!("unsupported Git object format: {object_format}"));
  }
  let expected_oid_hex_length = if object_format == "sha1" { 40 } else { 64 };
  if args.commit.len() != expected_oid_hex_length
    || !args
      .commit
      .bytes()
      .all(|byte| byte.is_ascii_digit() || (b'a'..=b'f').contains(&byte))
  {
    return fail("commit must be a lowercase object ID for the repository's Git object format");
  }
  git_output(
    &repository,
    &["cat-file", "-e", &format!("{}^{{commit}}", args.commit)],
    &deadline,
  )?;
  let mut verify_entry_data = Vec::new();
  let mut verify_entry_path: Vec<u8> = Vec::new();
  let mut verify_batch_data: Vec<(Vec<u8>, Vec<u8>)> = Vec::new();
  if args.verify_batch_size > 0 {
    if args.verify_manifest.is_none()
      || args.verify_entry.is_some()
      || args.verify_batch_size > 24_000_000
    {
      return fail(
        "--verify-batch-size requires a manifest and a bounded batch without --verify-entry",
      );
    }
    let mut buffer = vec![0u8; args.verify_batch_size as usize + 1];
    let read = read_all(stdin, &mut buffer)?;
    if read != args.verify_batch_size as usize {
      return fail("served public batch input length differs from its declared size");
    }
    buffer.truncate(read);
    verify_batch_data = parse_served_batch(&buffer)?;
  }
  if let Some(path) = &args.verify_entry {
    if args.verify_manifest.is_none() {
      return fail("--verify-entry requires --verify-manifest");
    }
    verify_entry_path = path.clone();
    if args.verify_entry_size > args.max_file_bytes {
      return fail("served public entry exceeds the per-file byte limit");
    }
    let mut buffer = vec![0u8; args.verify_entry_size as usize + 1];
    let read = read_all(stdin, &mut buffer)?;
    if read != args.verify_entry_size as usize {
      return fail("served public entry input length differs from its declared size");
    }
    buffer.truncate(read);
    verify_entry_data = buffer;
  }
  let mut limits = Limits::new(
    args.max_entries,
    args.max_file_bytes,
    args.max_total_bytes,
    args.max_manifest_bytes,
  );
  let mut manifest_entries: Option<Vec<ManifestEntry>> =
    if args.manifest_out.is_some() || args.verify_manifest.is_some() {
      Some(Vec::new())
    } else {
      None
    };
  let selections = load_selections(
    &repository,
    &args.commit,
    &args.vault_path,
    &args.public_paths,
    &deadline,
  )?;
  let report = verify_root(
    &args.source_root,
    &repository,
    &args.commit,
    &args.vault_path,
    &object_format,
    &mut limits,
    &deadline,
    manifest_entries.as_mut(),
    &selections,
  )?;
  let expected_manifest = match &manifest_entries {
    Some(entries) => Some(manifest_payload(
      &args.commit,
      &args.vault_path,
      &object_format,
      &report.public_tree_id,
      entries,
    )?),
    None => None,
  };
  let protected = ProtectedRoots {
    roots: manifest_protected_roots
      .iter()
      .map(|root| root.clone().into_bytes())
      .collect(),
  };
  if args.prepared_shape {
    let mut path_budget = args.max_shape_path_bytes;
    let source_shape = tree_shape(&args.source_root, args.max_entries, &mut path_budget, &deadline)?;
    let mirror_shape = tree_shape(&args.mirror_root, args.max_entries, &mut path_budget, &deadline)?;
    if source_shape != mirror_shape {
      return fail("prepared mirror paths and entry types differ from the pristine source");
    }
    let assets = verify_prepared_assets(
      &args.source_root,
      &args.mirror_root,
      &source_shape,
      &mut limits,
      &deadline,
    )?;
    let markdown = read_prepared_markdown(
      &args.source_root,
      &args.mirror_root,
      &source_shape,
      &mut limits,
      &deadline,
      args.max_markdown_contract_bytes.min(args.max_file_bytes),
      &args.prepared_project,
    )?;
    if let Some(path) = &args.verify_manifest {
      verify_manifest(
        path,
        expected_manifest.as_ref().expect("manifest computed"),
        args.max_manifest_bytes,
        args.max_entries,
        &deadline,
      )?;
    }
    if !verify_entry_path.is_empty() {
      verify_served_entry(&verify_entry_path, &verify_entry_data, expected_manifest.as_ref().expect("manifest computed"), args.max_file_bytes)?;
    }
    if args.verify_batch_size > 0 {
      verify_served_batch(
        &verify_batch_data,
        expected_manifest.as_ref().expect("manifest computed"),
        args.max_file_bytes,
        &deadline,
        &args.verify_complete_prefix,
      )?;
    }
    if let Some(path) = &args.manifest_out {
      let bytes = manifest_document(
        expected_manifest.as_ref().expect("manifest computed"),
        args.max_manifest_bytes,
      )?;
      write_manifest(path, &bytes, &protected)?;
    }
    writeln!(
      out,
      "verified prepared mirror shape, {assets} non-Markdown files, and {markdown} Markdown contents against {} pinned public files",
      report.files
    )
    .map_err(|error| VerifyError(error.to_string()))?;
    return Ok(());
  }
  let mirror_report = verify_root(
    &args.mirror_root,
    &repository,
    &args.commit,
    &args.vault_path,
    &object_format,
    &mut limits,
    &deadline,
    None,
    &selections,
  )?;
  if report.files != mirror_report.files || report.entries != mirror_report.entries {
    return fail("source and mirror public trees differ");
  }
  if let Some(path) = &args.verify_manifest {
    verify_manifest(
      path,
      expected_manifest.as_ref().expect("manifest computed"),
      args.max_manifest_bytes,
      args.max_entries,
      &deadline,
    )?;
  }
  if !verify_entry_path.is_empty() {
    verify_served_entry(&verify_entry_path, &verify_entry_data, expected_manifest.as_ref().expect("manifest computed"), args.max_file_bytes)?;
  }
  if args.verify_batch_size > 0 {
    verify_served_batch(
      &verify_batch_data,
      expected_manifest.as_ref().expect("manifest computed"),
      args.max_file_bytes,
      &deadline,
      &args.verify_complete_prefix,
    )?;
  }
  if let Some(path) = &args.manifest_out {
    let bytes = manifest_document(
      expected_manifest.as_ref().expect("manifest computed"),
      args.max_manifest_bytes,
    )?;
    write_manifest(path, &bytes, &protected)?;
  }
  writeln!(
    out,
    "verified {} public files in source and mirror for {} ({} bytes checked)",
    report.files, args.commit, limits.total_bytes
  )
  .map_err(|error| VerifyError(error.to_string()))?;
  Ok(())
}

fn read_all(stdin: &mut dyn Read, buffer: &mut [u8]) -> Result<usize> {
  let mut read = 0;
  while read < buffer.len() {
    match stdin.read(&mut buffer[read..]) {
      Ok(0) => break,
      Ok(count) => read += count,
      Err(error) => {
        return fail(format!("could not read served input: {error}"))
      }
    }
  }
  Ok(read)
}

/// CLI-compatible entrypoint. `argv` excludes the program name; `stdin`
/// carries `--verify-entry`/`--verify-batch-size` bodies. Returns the
/// process exit code and mirrors the Python verifier's stdout/stderr.
pub(crate) fn verifier_main_with(argv: &[String], stdin: &mut dyn Read) -> i32 {
  let args = match parse_args(argv) {
    Ok(args) => args,
    Err(error) => {
      eprintln!("public archive verification failed: {error}");
      return 1;
    }
  };
  match run(&args, stdin) {
    Ok(()) => 0,
    Err(error) => {
      eprintln!("public archive verification failed: {error}");
      1
    }
  }
}

/// The hidden CLI route that re-enters the public archive verifier from the
/// running app binary (the same self-exec pattern as
/// `--public-session-preparation`).
pub const VERIFIER_ROUTE: &str = "--public-verifier";

/// Verifier entrypoint reading stdin from the process standard input. A
/// leading route marker (inserted by self-exec parents) is stripped before
/// the fixed argv contract is parsed.
pub fn verifier_main(argv: &[String]) -> i32 {
  let mut args = argv.to_vec();
  if args.first().map(String::as_str) == Some(VERIFIER_ROUTE) {
    args.remove(0);
  }
  let mut stdin = std::io::stdin();
  verifier_main_with(&args, &mut stdin)
}

/// Read a bounded file body (manifests, markdown, stdin-adjacent buffers).
pub(crate) fn read_bounded(
  fd: &rustix::fd::OwnedFd,
  label: &str,
  limit: u64,
  changed_message: &str,
) -> Result<Vec<u8>> {
  use rustix::fd::AsFd as _;
  let before = stable_stat(&fstat(fd)?);
  let mut body = Vec::new();
  let mut buffer = vec![0u8; CHUNK_BYTES];
  loop {
    let read = rustix::io::read(fd.as_fd(), &mut buffer).map_err(|error| {
      VerifyError(format!("{label} changed or exceeded its byte limit while reading: {error}"))
    })?;
    if read == 0 {
      break;
    }
    body.extend_from_slice(&buffer[..read]);
    if (body.len() as u64) > limit {
      return fail(format!("{label} exceeds the per-file byte limit"));
    }
  }
  let after = stable_stat(&fstat(fd)?);
  if before != after {
    return fail(changed_message.to_string());
  }
  Ok(body)
}
