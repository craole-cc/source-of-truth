//! Parse the deliberately restricted Agent Skills frontmatter dialect.
use crate::__internal::prelude::*;
use {
  super::error::{
    Error,
    Result,
  },
};

const MAX_FRONTMATTER_BYTES: usize = 65_536;
const AGENT_FIELDS: &[&str] = &[
  "name",
  "description",
  "license",
  "compatibility",
  "allowed-tools",
  "argument-hint",
  "user-invocable",
  "disable-model-invocation",
  "context",
  "metadata",
];

fn scalar(raw: &str) -> Result<String> {
  let value = raw.trim();
  if value.starts_with('\'') {
    if value.len() < 2 || !value.ends_with('\'') {
      return Err(Error::invalid("invalid single-quoted frontmatter scalar"));
    }
    let inner = &value[1..value.len() - 1];
    let mut chars = inner.chars();
    let mut result = String::new();
    while let Some(ch) = chars.next() {
      if ch == '\'' && chars.next() != Some('\'') {
        return Err(Error::invalid("invalid single-quoted frontmatter scalar"));
      }
      result.push(ch);
    }
    return Ok(result);
  }
  if value.starts_with('"') {
    let parsed: serde_json::Value = serde_json::from_str(value).map_err(|source| Error::ScalarJson { source })?;
    return parsed
      .as_str()
      .map(str::to_owned)
      .ok_or_else(|| Error::invalid("frontmatter scalar must be a string"));
  }
  if value.is_empty()
    || value.starts_with(['[', '>', '{', '}', '|', '&', '*', '!', '%', '@', '`'])
    || value.contains(": ")
    || value.contains(" #")
  {
    return Err(Error::invalid("unsupported plain frontmatter scalar"));
  }
  if ["null", "true", "false", "yes", "no", "on", "off", "~"].contains(&value.to_ascii_lowercase().as_str()) {
    return Err(Error::invalid("frontmatter scalar must be a string"));
  }
  Ok(value.to_owned())
}

pub fn parse(data: &[u8]) -> Result<BTreeMap<String, String>> {
  if !data.starts_with(b"---\n") && !data.starts_with(b"---\r\n") {
    return Err(Error::invalid("SKILL.md has missing or oversized frontmatter"));
  }
  let mut end = None;
  let mut offset = 0;
  for line in byte_lines(data) {
    offset += line.len();
    if offset > MAX_FRONTMATTER_BYTES {
      return Err(Error::invalid("SKILL.md frontmatter exceeds the 65536-byte limit"));
    }
    let delimiter = line.strip_suffix(b"\n").unwrap_or(line);
    let delimiter = delimiter.strip_suffix(b"\r").unwrap_or(delimiter);
    if offset > line.len() && delimiter == b"---" {
      end = Some(offset);
      break;
    }
  }
  let header = &data[..end.ok_or_else(|| Error::invalid("SKILL.md frontmatter has no closing delimiter"))?];
  let text = std::str::from_utf8(header).map_err(|source| Error::FrontmatterUtf8 { source })?;
  let mut fields = BTreeMap::new();
  let mut metadata_seen = false;
  let mut metadata_closed = false;
  let mut metadata_value = None;
  for line in text
    .split([
      '\n', '\r', '\u{b}', '\u{c}', '\u{1c}', '\u{1d}', '\u{1e}', '\u{85}', '\u{2028}', '\u{2029}',
    ])
    .skip(1)
  {
    if line == "---" {
      break;
    }
    if line.trim().is_empty() || line.trim_start().starts_with('#') {
      continue;
    }
    if line.starts_with("  ") {
      if !metadata_seen || metadata_closed || !line.starts_with("  sot:") {
        return Err(Error::invalid("metadata must contain only the sot field"));
      }
      if metadata_value.is_some() {
        return Err(Error::invalid("duplicate metadata.sot field"));
      }
      metadata_value = Some(scalar(&line[6..])?);
      metadata_closed = true;
      continue;
    }
    if line.starts_with(char::is_whitespace) {
      return Err(Error::invalid("unsupported frontmatter indentation"));
    }
    let (key, value) = line
      .split_once(':')
      .ok_or_else(|| Error::invalid("invalid frontmatter key"))?;
    let valid_key = {
      let mut bytes = key.bytes();
      bytes.next().is_some_and(|first| first.is_ascii_lowercase())
        && bytes.all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-')
    };
    if !valid_key {
      return Err(Error::invalid("invalid frontmatter key"));
    }
    if !AGENT_FIELDS.contains(&key) {
      return Err(Error::invalid(format!(
        "unsupported Agent Skills frontmatter field: {key}"
      )));
    }
    if fields.contains_key(key) || (key == "metadata" && metadata_seen) {
      return Err(Error::invalid(format!("duplicate frontmatter field: {key}")));
    }
    if key == "metadata" {
      if !value.trim().is_empty() {
        return Err(Error::invalid("metadata must be a mapping"));
      }
      metadata_seen = true;
    } else {
      fields.insert(key.to_owned(), scalar(value)?);
    }
  }
  fields.insert(
    "metadata.sot".into(),
    metadata_value.ok_or_else(|| Error::invalid("metadata.sot is required"))?,
  );
  if fields.get("name").is_none_or(String::is_empty) || fields.get("description").is_none_or(String::is_empty) {
    return Err(Error::invalid("name and description are required"));
  }
  if fields["description"].len() > 1024 {
    return Err(Error::invalid("description exceeds 1024 UTF-8 bytes"));
  }
  if fields.get("compatibility").is_some_and(|v| v.len() > 500) {
    return Err(Error::invalid("compatibility exceeds 500 UTF-8 bytes"));
  }
  for field in ["user-invocable", "disable-model-invocation"] {
    if fields.get(field).is_some_and(|v| v != "true" && v != "false") {
      return Err(Error::invalid(format!("{field} must be true or false")));
    }
  }
  Ok(fields)
}

// Python's bytes.splitlines recognises CR, LF and CRLF, including a final
// unterminated line. Keep byte offsets so the limit includes delimiters.
fn byte_lines(data: &[u8]) -> impl Iterator<Item = &[u8]> {
  let mut offset = 0;
  std::iter::from_fn(move || {
    if offset == data.len() {
      return None;
    }
    let start = offset;
    while offset < data.len() && data[offset] != b'\r' && data[offset] != b'\n' {
      offset += 1;
    }
    if offset < data.len() {
      let cr = data[offset] == b'\r';
      offset += 1;
      if cr && data.get(offset) == Some(&b'\n') {
        offset += 1;
      }
    }
    Some(&data[start..offset])
  })
}

#[cfg(test)]
mod tests {
  use super::*;
  #[test]
  fn scalar_forms_and_failures() {
    assert_eq!(scalar("'it''s'").unwrap(), "it's");
    assert_eq!(scalar("\"hello\"").unwrap(), "hello");
    assert!(scalar("'bad'quote'").is_err());
    assert!(scalar("true").is_err());
  }
  #[test]
  fn parses_required_metadata_and_checks_duplicates() {
    let text = b"---\nname: example\ndescription: Example\nmetadata:\n  sot: '{}'\n---\nbody";
    assert_eq!(parse(text).unwrap()["name"], "example");
    let duplicate = b"---\nname: one\nname: two\n---\n";
    assert_eq!(
      parse(duplicate).unwrap_err().to_string(),
      "duplicate frontmatter field: name"
    );
  }

  #[test]
  fn accepts_crlf_and_rejects_unclosed_or_non_utf8_header() {
    let valid = b"---\r\nname: example\r\ndescription: Example\r\nmetadata:\r\n  sot: '{}'\r\n---\r\nbody";
    assert_eq!(parse(valid).unwrap()["metadata.sot"], "{}");
    assert!(parse(b"---\nname: example\n").is_err());
    assert!(parse(b"---\nname: \xff\n---\n").is_err());
  }

  #[test]
  fn description_and_compatibility_limits_count_utf8_bytes() {
    let document = |description: &str, compatibility: &str| {
      format!(
        "---\nname: example\ndescription: {description}\ncompatibility: {compatibility}\nmetadata:\n  sot: '{{}}'\n---\n"
      )
    };
    assert!(parse(document(&"x".repeat(1024), &"x".repeat(500)).as_bytes()).is_ok());
    assert!(parse(document(&"é".repeat(513), "x").as_bytes()).is_err());
    assert!(parse(document("x", &"x".repeat(501)).as_bytes()).is_err());
  }

  #[test]
  fn bare_cr_lines_and_metadata_placement() {
    let doc = b"---\nname: example\rdescription: Example\rmetadata:\r  sot: '{}'\r---\rbody";
    assert_eq!(parse(doc).unwrap()["name"], "example");
    let misplaced = b"---\nname: example\n  sot: '{}'\n---\n";
    assert_eq!(
      parse(misplaced).unwrap_err().to_string(),
      "metadata must contain only the sot field"
    );
    let indented = b"---\n name: example\n---\n";
    assert_eq!(
      parse(indented).unwrap_err().to_string(),
      "unsupported frontmatter indentation"
    );
  }
}
