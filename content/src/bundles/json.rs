//! Parse and validate the metadata.sot JSON object.
//!
//! Python's json module accepts NaN and Infinity, keeps arbitrary precision
//! integers and turns lone surrogates into errors. This parser reproduces those
//! decisions so the reported message stays identical, and it rejects duplicate
//! keys at every nesting depth like the `object_pairs_hook` it mirrors.
#[allow(unused_imports)]
#[rustfmt::skip]
use crate::__internal::prelude::*;
use super::{
  error::{
    Error,
    Result,
  },
  patterns::{
    DATE,
    ENTRY_ID,
    SKILL_ID,
    SOURCE_VERSION,
    full_match,
  },
  url,
};

const BUNDLE_REQUIRED: &[&str] = &[
  "id",
  "type",
  "title",
  "created",
  "modified",
  "author",
  "source_tool",
  "visibility",
  "lifecycle",
  "tags",
  "version",
  "status",
  "tools",
  "agents",
  "secrets",
];
const BUNDLE_OPTIONAL: &[&str] = &["supersedes", "superseded_by", "expires", "confidence", "published"];
const BUNDLE_STRINGS: &[&str] = &[
  "id",
  "type",
  "title",
  "created",
  "modified",
  "author",
  "source_tool",
  "visibility",
  "lifecycle",
  "status",
];
const BUNDLE_LIFECYCLES: &[&str] = &["draft", "active", "superseded", "expired"];
const BUNDLE_STATUSES: &[&str] = &["draft", "active", "deprecated"];
const IDENTIFIERS: &[&str] = &["cursor", "claude-code", "codex", "hermes", "pi", "manual"];
const PUBLISHED_FIELDS: &[&str] = &["target", "url", "published_at", "source_version"];

#[derive(Clone, Debug, PartialEq)]
pub enum Json {
  Null,
  Boolean(bool),
  // Python integers have no size limit; the literal text keeps the value exact.
  Integer(String),
  Number(String),
  String(String),
  Array(Vec<Self>),
  // Python's object_pairs_hook sees every pair, including duplicates.
  Object(Vec<(String, Self)>),
}

impl Json {
  pub fn as_str(&self) -> Option<&str> {
    match self {
      Self::String(value) => Some(value),
      _ => None,
    }
  }

  fn as_array(&self) -> Option<&[Self]> {
    match self {
      Self::Array(items) => Some(items),
      _ => None,
    }
  }

  fn as_object(&self) -> Option<&[(String, Self)]> {
    match self {
      Self::Object(pairs) => Some(pairs),
      _ => None,
    }
  }

  // Python treats bool as an int subclass, so both checks must exclude it.
  fn is_integer(&self) -> bool {
    match self {
      Self::Integer(_) => true,
      Self::Number(text) => !text.contains(['.', 'e', 'E']),
      _ => false,
    }
  }

  const fn is_number(&self) -> bool {
    matches!(self, Self::Integer(_) | Self::Number(_))
  }

  fn as_f64(&self) -> Option<f64> {
    match self {
      Self::Integer(text) | Self::Number(text) => text.parse().ok(),
      _ => None,
    }
  }

  pub fn get(&self, key: &str) -> Option<&Self> {
    self
      .as_object()?
      .iter()
      .find(|(name, _)| name == key)
      .map(|(_, value)| value)
  }
}

pub fn parse(raw: &str) -> Result<Json> {
  let mut parser = Parser {
    bytes: raw.as_bytes(),
    offset: 0,
  };
  parser.skip_whitespace();
  let value = parser.value()?;
  parser.skip_whitespace();
  if parser.offset != parser.bytes.len() {
    return Err(Error::invalid("metadata.sot must contain valid JSON"));
  }
  Ok(value)
}

struct Parser<'a> {
  bytes: &'a [u8],
  offset: usize,
}

impl Parser<'_> {
  fn peek(&self) -> Option<u8> {
    self.bytes.get(self.offset).copied()
  }

  fn fail() -> Error {
    Error::invalid("metadata.sot must contain valid JSON")
  }

  fn expect(&mut self, byte: u8) -> Result<()> {
    if self.peek() == Some(byte) {
      self.offset += 1;
      Ok(())
    } else {
      Err(Self::fail())
    }
  }

  fn literal(&mut self, word: &str) -> Result<()> {
    if self.bytes[self.offset..].starts_with(word.as_bytes()) {
      self.offset += word.len();
      Ok(())
    } else {
      Err(Self::fail())
    }
  }

  fn skip_whitespace(&mut self) {
    while matches!(self.peek(), Some(b' ' | b'\t' | b'\n' | b'\r')) {
      self.offset += 1;
    }
  }

  fn value(&mut self) -> Result<Json> {
    match self.peek() {
      Some(b'{') => self.object(),
      Some(b'[') => self.array(),
      Some(b'"') => Ok(Json::String(self.string()?)),
      Some(b't') => {
        self.literal("true")?;
        Ok(Json::Boolean(true))
      }
      Some(b'f') => {
        self.literal("false")?;
        Ok(Json::Boolean(false))
      }
      Some(b'n') => {
        self.literal("null")?;
        Ok(Json::Null)
      }
      Some(b'N') => {
        self.literal("NaN")?;
        // Python's json accepts NaN; the schema checks reject it later.
        Ok(Json::Number("NaN".into()))
      }
      Some(b'I') => {
        self.literal("Infinity")?;
        Ok(Json::Number("Infinity".into()))
      }
      Some(b'-') => {
        if self.bytes[self.offset..].starts_with(b"-Infinity") {
          self.offset += 9;
          return Ok(Json::Number("-Infinity".into()));
        }
        self.number()
      }
      Some(byte) if byte.is_ascii_digit() => self.number(),
      _ => Err(Self::fail()),
    }
  }

  fn object(&mut self) -> Result<Json> {
    self.expect(b'{')?;
    let mut pairs: Vec<(String, Json)> = Vec::new();
    self.skip_whitespace();
    if self.peek() == Some(b'}') {
      self.offset += 1;
      return Ok(Json::Object(pairs));
    }
    loop {
      self.skip_whitespace();
      let key = self.string()?;
      self.skip_whitespace();
      self.expect(b':')?;
      self.skip_whitespace();
      let value = self.value()?;
      if pairs.iter().any(|(existing, _)| *existing == key) {
        return Err(Error::invalid(format!("metadata.sot contains duplicate field: {key}")));
      }
      pairs.push((key, value));
      self.skip_whitespace();
      match self.peek() {
        Some(b',') => self.offset += 1,
        Some(b'}') => {
          self.offset += 1;
          return Ok(Json::Object(pairs));
        }
        _ => return Err(Self::fail()),
      }
    }
  }

  fn array(&mut self) -> Result<Json> {
    self.expect(b'[')?;
    let mut items: Vec<Json> = Vec::new();
    self.skip_whitespace();
    if self.peek() == Some(b']') {
      self.offset += 1;
      return Ok(Json::Array(items));
    }
    loop {
      self.skip_whitespace();
      items.push(self.value()?);
      self.skip_whitespace();
      match self.peek() {
        Some(b',') => self.offset += 1,
        Some(b']') => {
          self.offset += 1;
          return Ok(Json::Array(items));
        }
        _ => return Err(Self::fail()),
      }
    }
  }

  fn string(&mut self) -> Result<String> {
    self.expect(b'"')?;
    let mut text = String::new();
    loop {
      let byte = self.peek().ok_or_else(Self::fail)?;
      self.offset += 1;
      match byte {
        b'"' => return Ok(text),
        b'\\' => {
          let escape = self.peek().ok_or_else(Self::fail)?;
          self.offset += 1;
          match escape {
            b'"' => text.push('"'),
            b'\\' => text.push('\\'),
            b'/' => text.push('/'),
            b'b' => text.push('\u{8}'),
            b'f' => text.push('\u{c}'),
            b'n' => text.push('\n'),
            b'r' => text.push('\r'),
            b't' => text.push('\t'),
            b'u' => {
              let code = self.hex4()?;
              // Python rejects lone surrogates; a valid pair joins into one char.
              let ch = match code {
                0xDC00..=0xDFFF => return Err(Self::fail()),
                0xD800..=0xDBFF => {
                  if self.bytes[self.offset..].starts_with(b"\\u") {
                    self.offset += 2;
                    let low = self.hex4()?;
                    if !(0xDC00..=0xDFFF).contains(&low) {
                      return Err(Self::fail());
                    }
                    let combined = 0x10000 + ((u32::from(code) - 0xD800) << 10) + (u32::from(low) - 0xDC00);
                    char::from_u32(combined).ok_or_else(Self::fail)?
                  } else {
                    return Err(Self::fail());
                  }
                }
                other => char::from_u32(u32::from(other)).ok_or_else(Self::fail)?,
              };
              text.push(ch);
            }
            _ => return Err(Self::fail()),
          }
        }
        other if other < 0x20 => return Err(Self::fail()),
        byte => {
          // Copy one whole UTF-8 sequence; invalid input fails the same way.
          let start = self.offset - 1;
          let width = utf8_width(byte);
          let end = start.saturating_add(width).min(self.bytes.len());
          let chunk = std::str::from_utf8(&self.bytes[start..end]).map_err(|_| Self::fail())?;
          text.push_str(chunk);
          self.offset = end;
        }
      }
    }
  }

  fn hex4(&mut self) -> Result<u16> {
    let digits = self.bytes.get(self.offset..self.offset + 4).ok_or_else(Self::fail)?;
    let text = std::str::from_utf8(digits).map_err(|_| Self::fail())?;
    let value = u16::from_str_radix(text, 16).map_err(|_| Self::fail())?;
    self.offset += 4;
    Ok(value)
  }

  fn number(&mut self) -> Result<Json> {
    let start = self.offset;
    if self.peek() == Some(b'-') {
      self.offset += 1;
    }
    // Strict JSON integer part: 0 | [1-9][0-9]*.
    match self.peek() {
      Some(b'0') => {
        self.offset += 1;
        if self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
          return Err(Self::fail());
        }
      }
      Some(byte) if byte.is_ascii_digit() => {
        while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
          self.offset += 1;
        }
      }
      _ => return Err(Self::fail()),
    }
    if self.peek() == Some(b'.') {
      self.offset += 1;
      let digits = self.offset;
      while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
        self.offset += 1;
      }
      if self.offset == digits {
        return Err(Self::fail());
      }
    }
    if matches!(self.peek(), Some(b'e' | b'E')) {
      self.offset += 1;
      if matches!(self.peek(), Some(b'+' | b'-')) {
        self.offset += 1;
      }
      let digits = self.offset;
      while self.peek().is_some_and(|byte| byte.is_ascii_digit()) {
        self.offset += 1;
      }
      if self.offset == digits {
        return Err(Self::fail());
      }
    }
    let text = std::str::from_utf8(&self.bytes[start..self.offset]).map_err(|_| Self::fail())?;
    // Reuse the float grammar check before classifying the literal.
    if text.parse::<f64>().is_err() {
      return Err(Self::fail());
    }
    let is_integer = !text.contains(['.', 'e', 'E']);
    Ok(if is_integer {
      Json::Integer(text.into())
    } else {
      Json::Number(text.into())
    })
  }
}

const fn utf8_width(first: u8) -> usize {
  match first {
    0x00..=0x7F => 1,
    0xC0..=0xDF => 2,
    0xE0..=0xEF => 3,
    _ => 4,
  }
}

pub fn validate(raw: &str, name: &str, visibility: &str) -> Result<Json> {
  let metadata = parse(raw).map_err(|_| Error::invalid("metadata.sot must contain valid JSON"))?;
  let object = metadata
    .as_object()
    .ok_or_else(|| Error::invalid("metadata.sot must contain a JSON object"))?;
  if !BUNDLE_REQUIRED
    .iter()
    .all(|key| object.iter().any(|(pair, _)| pair == key))
    || object.iter().any(|(key, _)| {
      !BUNDLE_REQUIRED.contains(&key.as_str()) && !BUNDLE_OPTIONAL.contains(&key.as_str()) && key != "companion"
    })
  {
    return Err(Error::invalid("metadata.sot does not match the skill schema fields"));
  }
  if BUNDLE_STRINGS
    .iter()
    .any(|key| metadata.get(key).is_none_or(|value| Json::as_str(value).is_none()))
  {
    return Err(Error::invalid("metadata.sot string fields must be strings"));
  }
  if metadata.get("type").and_then(Json::as_str) != Some("skill")
    || metadata.get("visibility").and_then(Json::as_str) != Some(visibility)
  {
    return Err(Error::invalid(
      "metadata.sot type or visibility does not match bundle placement",
    ));
  }
  let identity = metadata.get("id").and_then(Json::as_str).unwrap_or_default();
  if identity != format!("skill-{name}") || !full_match(SKILL_ID, identity) {
    return Err(Error::invalid("metadata.sot ID must be skill-<name>"));
  }
  let title = metadata.get("title").and_then(Json::as_str).unwrap_or_default();
  if title.is_empty() || title.len() > 512 {
    return Err(Error::invalid(
      "metadata.sot title must be a non-empty string of at most 512 UTF-8 bytes",
    ));
  }
  if !full_match(DATE, metadata.get("created").and_then(Json::as_str).unwrap_or_default())
    || !full_match(
      DATE,
      metadata.get("modified").and_then(Json::as_str).unwrap_or_default(),
    )
  {
    return Err(Error::invalid("metadata.sot dates must use YYYY-MM-DD"));
  }
  if !IDENTIFIERS.contains(&metadata.get("author").and_then(Json::as_str).unwrap_or_default())
    || !IDENTIFIERS.contains(&metadata.get("source_tool").and_then(Json::as_str).unwrap_or_default())
  {
    return Err(Error::invalid(
      "metadata.sot author and source_tool must be recognized identifiers",
    ));
  }
  if !BUNDLE_LIFECYCLES.contains(&metadata.get("lifecycle").and_then(Json::as_str).unwrap_or_default()) {
    return Err(Error::invalid("metadata.sot lifecycle is invalid"));
  }
  if !BUNDLE_STATUSES.contains(&metadata.get("status").and_then(Json::as_str).unwrap_or_default()) {
    return Err(Error::invalid("metadata.sot status is invalid"));
  }
  if !metadata.get("version").is_some_and(Json::is_integer)
    || !metadata
      .get("version")
      .and_then(Json::as_f64)
      .is_some_and(|version| version >= 1.0)
  {
    return Err(Error::invalid("metadata.sot version must be a positive integer"));
  }
  validate_string_array_fields(&metadata)?;
  validate_optional_fields(&metadata)?;
  validate_published(&metadata)?;
  if let Some(companion) = metadata.get("companion")
    && !companion.as_str().is_some_and(|value| full_match(SKILL_ID, value))
  {
    return Err(Error::invalid("metadata.sot companion must be a skill ID"));
  }
  Ok(metadata)
}

fn validate_string_array_fields(metadata: &Json) -> Result<()> {
  for field in ["tags", "tools", "agents", "secrets"] {
    let items = metadata.get(field).and_then(Json::as_array);
    if items.is_none_or(|items| items.iter().any(|item| item.as_str().is_none_or(str::is_empty))) {
      return Err(Error::invalid(format!(
        "metadata.sot {field} must be a list of non-empty strings"
      )));
    }
  }
  Ok(())
}

fn validate_optional_fields(metadata: &Json) -> Result<()> {
  if let Some(supersedes) = metadata.get("supersedes") {
    let items = supersedes.as_array();
    if items.is_none_or(|items| {
      items
        .iter()
        .any(|item| item.as_str().is_none_or(|id| !full_match(ENTRY_ID, id)))
    }) {
      return Err(Error::invalid("metadata.sot supersedes must contain valid entry IDs"));
    }
  }
  if let Some(superseded_by) = metadata.get("superseded_by")
    && !superseded_by.as_str().is_some_and(|value| full_match(ENTRY_ID, value))
  {
    return Err(Error::invalid("metadata.sot superseded_by must be a valid entry ID"));
  }
  if let Some(expires) = metadata.get("expires")
    && !expires.as_str().is_some_and(|value| full_match(DATE, value))
  {
    return Err(Error::invalid("metadata.sot expires must use YYYY-MM-DD"));
  }
  if let Some(confidence) = metadata.get("confidence")
    && (!confidence.is_number() || !confidence.as_f64().is_some_and(|value| (0.0..=1.0).contains(&value)))
  {
    return Err(Error::invalid("metadata.sot confidence must be a number from 0 to 1"));
  }
  Ok(())
}

fn validate_published(metadata: &Json) -> Result<()> {
  if let Some(published) = metadata.get("published") {
    let complete = published.as_array().is_some_and(|published| {
      published.iter().all(|item| {
        let Some(pairs) = item.as_object() else { return false };
        if pairs.len() != PUBLISHED_FIELDS.len()
          || !PUBLISHED_FIELDS
            .iter()
            .all(|field| pairs.iter().any(|(key, _)| key == field))
        {
          return false;
        }
        let non_empty_values = pairs
          .iter()
          .filter_map(|(_, value)| value.as_str())
          .filter(|value| !value.is_empty())
          .count();
        if non_empty_values != pairs.len() {
          return false;
        }
        let field = |name: &str| {
          pairs
            .iter()
            .find(|(key, _)| key == name)
            .and_then(|(_, value)| value.as_str())
        };
        url::valid_url(field("url").unwrap_or_default())
          && url::valid_rfc3339(field("published_at").unwrap_or_default())
          && full_match(SOURCE_VERSION, field("source_version").unwrap_or_default())
      })
    });
    if !complete {
      return Err(Error::invalid(
        "metadata.sot published must contain complete publication records",
      ));
    }
  }
  Ok(())
}

#[cfg(test)]
mod tests {
  use super::*;

  fn base() -> String {
    let fields = vec![
      "\"id\": \"skill-example\"".to_owned(),
      "\"type\": \"skill\"".to_owned(),
      "\"title\": \"Example\"".to_owned(),
      "\"created\": \"2026-01-01\"".to_owned(),
      "\"modified\": \"2026-01-02\"".to_owned(),
      "\"author\": \"manual\"".to_owned(),
      "\"source_tool\": \"manual\"".to_owned(),
      "\"visibility\": \"internal\"".to_owned(),
      "\"lifecycle\": \"active\"".to_owned(),
      "\"status\": \"active\"".to_owned(),
      "\"tags\": []".to_owned(),
      "\"tools\": []".to_owned(),
      "\"agents\": []".to_owned(),
      "\"secrets\": []".to_owned(),
      "\"version\": 1".to_owned(),
    ];
    format!("{{{}}}", fields.join(","))
  }

  fn with(extra: &str) -> String {
    let base = base();
    format!("{}, {}}}", &base[..base.len() - 1], extra)
  }

  fn message(raw: &str) -> String {
    validate(raw, "example", "internal").unwrap_err().to_string()
  }

  #[test]
  fn accepts_a_valid_document() {
    assert!(validate(&base(), "example", "internal").is_ok());
  }

  #[test]
  fn schema_and_type_checks() {
    assert_eq!(message("[]"), "metadata.sot must contain a JSON object");
    let missing = base().replace("\"tags\": [],", "");
    assert_eq!(message(&missing), "metadata.sot does not match the skill schema fields");
    let unknown = with("\"extra\": 1");
    assert_eq!(message(&unknown), "metadata.sot does not match the skill schema fields");
    let wrong_type = base().replace("\"type\": \"skill\"", "\"type\": \"entry\"");
    assert_eq!(
      message(&wrong_type),
      "metadata.sot type or visibility does not match bundle placement"
    );
    let wrong_visibility = base().replace("\"internal\"", "\"public\"");
    assert_eq!(
      message(&wrong_visibility),
      "metadata.sot type or visibility does not match bundle placement"
    );
  }

  #[test]
  fn duplicate_keys_are_rejected_at_every_depth() {
    let duplicated = with("\"tags\": []");
    assert!(validate(&duplicated, "example", "internal").is_err());
    let nested = with(&format!(
      "\"published\": [{{\"target\": \"a\", \"url\": \"https://example.invalid/skill\", \"published_at\": \"2026-01-01T00:00:00Z\", \"source_version\": \"{}\", \"target\": \"b\"}}]",
      "a".repeat(40)
    ));
    assert!(validate(&nested, "example", "internal").is_err());
  }

  #[test]
  fn value_shape_checks() {
    let bad_version = base().replace("\"version\": 1", "\"version\": true");
    assert_eq!(message(&bad_version), "metadata.sot version must be a positive integer");
    let empty_tags = base().replace("\"tags\": []", "\"tags\": [\"\"]");
    assert_eq!(
      message(&empty_tags),
      "metadata.sot tags must be a list of non-empty strings"
    );
    let bad_confidence = base().replace("\"version\": 1", "\"version\": 1, \"confidence\": true");
    assert_eq!(
      message(&bad_confidence),
      "metadata.sot confidence must be a number from 0 to 1"
    );
    let good_confidence = base().replace("\"version\": 1", "\"version\": 1, \"confidence\": 0.5");
    assert!(validate(&good_confidence, "example", "internal").is_ok());
    let nan = base().replace("\"version\": 1", "\"version\": 1, \"confidence\": NaN");
    assert_eq!(message(&nan), "metadata.sot confidence must be a number from 0 to 1");
  }

  #[test]
  fn published_records_are_checked_completely() {
    let source = "a".repeat(40);
    let record = format!(
      "{{\"target\": \"a\", \"url\": \"https://example.invalid/skill\", \"published_at\": \"2026-01-01T00:00:00Z\", \"source_version\": \"{source}\"}}"
    );
    let good = with(&format!("\"published\": [{record}]"));
    assert!(validate(&good, "example", "internal").is_ok());
    let bad_url = good.replace("https://example.invalid", "relative/path");
    assert_eq!(
      message(&bad_url),
      "metadata.sot published must contain complete publication records"
    );
    let bad_time = good.replace("2026-01-01T00:00:00Z", "2026-02-30T00:00:00Z");
    assert_eq!(
      message(&bad_time),
      "metadata.sot published must contain complete publication records"
    );
    let bad_version = good.replace(&source, &"z".repeat(40));
    assert_eq!(
      message(&bad_version),
      "metadata.sot published must contain complete publication records"
    );
  }

  #[test]
  fn companion_and_optional_field_checks() {
    let good = with("\"companion\": \"skill-other\"");
    assert!(validate(&good, "example", "internal").is_ok());
    let bad = with("\"companion\": \"other\"");
    assert_eq!(message(&bad), "metadata.sot companion must be a skill ID");
    let non_str_companion = with("\"companion\": 5");
    assert_eq!(message(&non_str_companion), "metadata.sot companion must be a skill ID");
    let supersedes = with("\"supersedes\": [\"entry-one\"]");
    assert!(validate(&supersedes, "example", "internal").is_ok());
    let bad_supersedes = with("\"supersedes\": [\"Bad\"]");
    assert_eq!(
      message(&bad_supersedes),
      "metadata.sot supersedes must contain valid entry IDs"
    );
    let non_str_superseded_by = with("\"superseded_by\": 5");
    assert_eq!(
      message(&non_str_superseded_by),
      "metadata.sot superseded_by must be a valid entry ID"
    );
    let non_str_expires = with("\"expires\": 5");
    assert_eq!(message(&non_str_expires), "metadata.sot expires must use YYYY-MM-DD");
    let non_list_published = with("\"published\": \"x\"");
    assert_eq!(
      message(&non_list_published),
      "metadata.sot published must contain complete publication records"
    );
  }

  #[test]
  fn json_grammar_matches_python() {
    assert_eq!(
      parse("{\"a\": NaN}")
        .unwrap()
        .get("a")
        .unwrap()
        .as_f64()
        .map(f64::is_nan),
      Some(true)
    );
    let big = parse("{\"n\": 100000000000000000000000}").unwrap();
    assert_eq!(big.get("n").unwrap(), &Json::Integer("100000000000000000000000".into()));
    assert_eq!(parse("\"\\u00e9\\n\"").unwrap(), Json::String("é\n".into()));
    assert_eq!(parse("\"\\ud83d\\ude00\"").unwrap(), Json::String("😀".into()));
    assert!(parse("\"\\ud800\"").is_err());
    assert!(
      parse("{\"a\": 1, \"a\": 2}")
        .unwrap_err()
        .to_string()
        .contains("duplicate")
    );
    assert!(parse("nope").is_err());
    // Strict JSON number grammar, matching json.loads.
    assert!(parse("{\"a\": 01}").is_err());
    assert!(parse("{\"a\": 5.}").is_err());
    assert!(parse("{\"a\": .5}").is_err());
    assert!(parse("{\"a\": 1e}").is_err());
    assert!(parse("{\"a\": 1e5}").is_ok());
    assert!(parse("{\"a\": -0}").is_ok());
    assert!(parse("{\"a\": -Infinity}").is_ok());
    assert!(parse("{\"a\": -NaN}").is_err());
  }
}
