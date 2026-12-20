//! Parse the restricted frontmatter syntax used by rule selection.

use crate::__internal::prelude::*;

/// Parsed rule scope dimensions and their accepted values.
pub type Scope = BTreeMap<String, Vec<String>>;

pub struct Fields {
  pub metadata: BTreeMap<String, String>,
  lines: Vec<String>,
}

impl Fields {
  pub fn get(&self, key: &str) -> &str {
    self.metadata.get(key).map_or("", String::as_str)
  }

  pub fn active(&self) -> bool {
    self.get("type") == "rule" && self.get("lifecycle") == "active"
  }

  pub fn scope(&self, path: &Path) -> Result<Scope> {
    let lines: Vec<&str> = self
      .lines
      .iter()
      .map(String::as_str)
      .filter(|line| !line.trim().is_empty() && !line.trim_start().starts_with('#'))
      .collect();
    let invalid = || rule_error(path, "invalid or missing scope");
    let index = lines
      .iter()
      .position(|line| line.starts_with("scope:"))
      .ok_or_else(invalid)?;
    let value = lines[index]["scope:".len()..].trim();
    let mut scope = Scope::new();
    if let Some(inner) = value.strip_prefix('{').and_then(|v| v.strip_suffix('}')) {
      if inner.trim().is_empty() {
        return Ok(scope);
      }
      for field in split_fields(inner).ok_or_else(invalid)? {
        let (key, value) = field.split_once(':').ok_or_else(invalid)?;
        insert_scope(
          &mut scope,
          key.trim(),
          parse_list(value.trim()).ok_or_else(invalid)?,
          path,
        )?;
      }
      return Ok(scope);
    }
    if !value.is_empty() {
      return Err(invalid());
    }
    let mut index = index + 1;
    while index < lines.len() && lines[index].starts_with(char::is_whitespace) {
      let line = lines[index].strip_prefix("  ").ok_or_else(invalid)?;
      let (key, value) = line.split_once(':').ok_or_else(invalid)?;
      if !key.bytes().all(|c| c.is_ascii_lowercase() || c == b'_') {
        return Err(invalid());
      }
      let value = value.trim();
      index += 1;
      let values = if value.is_empty() {
        let mut values = Vec::new();
        while index < lines.len() && lines[index].starts_with("    - ") {
          values.push(scope_item(&lines[index][6..]).ok_or_else(invalid)?);
          index += 1;
        }
        if values.is_empty() {
          return Err(invalid());
        }
        values
      } else {
        parse_list(value).ok_or_else(invalid)?
      };
      insert_scope(&mut scope, key, values, path)?;
    }
    if scope.is_empty() {
      return Err(invalid());
    }
    Ok(scope)
  }
}

pub fn rule_error(path: &Path, reason: impl Into<String>) -> Error {
  Error::Rule {
    path: path.to_owned(),
    reason: reason.into(),
  }
}

pub fn valid_slug(value: &str) -> bool {
  !value.is_empty()
    && value
      .split('-')
      .all(|part| !part.is_empty() && part.bytes().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit()))
}

pub fn valid_id(value: &str) -> bool {
  value.strip_prefix("rule-").is_some_and(|tail| {
    !tail.is_empty()
      && tail
        .bytes()
        .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == b'-')
  })
}

fn insert_scope(scope: &mut Scope, key: &str, values: Vec<String>, path: &Path) -> Result<()> {
  if !matches!(key, "languages" | "paths" | "tasks" | "projects") || scope.contains_key(key) {
    return Err(rule_error(path, "unknown or duplicate scope field"));
  }
  if key == "projects" && values.iter().any(|value| !valid_slug(value)) {
    return Err(rule_error(path, "scope.projects must contain lowercase project slugs"));
  }
  scope.insert(key.to_owned(), values);
  Ok(())
}

fn scalar(value: &str) -> String {
  let value = value.trim();
  if value.len() >= 2
    && ((value.starts_with('"') && value.ends_with('"')) || (value.starts_with('\'') && value.ends_with('\'')))
  {
    return value[1..value.len() - 1].to_owned();
  }
  value.to_owned()
}

fn scope_item(value: &str) -> Option<String> {
  let raw = value.trim();
  if raw.starts_with(['"', '\'']) {
    let quote = raw.chars().next()?;
    if raw.len() < 3 || !raw.ends_with(quote) || raw[1..raw.len() - 1].chars().any(|c| "[]{}".contains(c) || c == quote)
    {
      return None;
    }
  } else if raw.is_empty()
    || !raw
      .bytes()
      .all(|c| c.is_ascii_alphanumeric() || b"_.*?/!+@,-".contains(&c))
  {
    return None;
  }
  Some(scalar(raw))
}

fn parse_list(value: &str) -> Option<Vec<String>> {
  let inner = value.strip_prefix('[')?.strip_suffix(']')?.trim();
  if inner.is_empty() {
    return Some(Vec::new());
  }
  split_fields(inner)?.into_iter().map(scope_item).collect()
}

fn split_fields(value: &str) -> Option<Vec<&str>> {
  let mut fields = Vec::new();
  let mut start = 0;
  let mut quote = None;
  let mut depth: usize = 0;
  for (index, character) in value.char_indices() {
    if character == '"' || character == '\'' {
      if quote == Some(character) {
        quote = None;
      } else if quote.is_none() {
        quote = Some(character);
      }
    } else if quote.is_none() {
      match character {
        '[' => depth += 1,
        ']' => depth = depth.checked_sub(1)?,
        ',' if depth == 0 => {
          fields.push(&value[start..index]);
          start = index + 1;
        }
        _ => {}
      }
    }
  }
  if quote.is_some() || depth != 0 {
    return None;
  }
  fields.push(&value[start..]);
  Some(fields)
}

pub fn frontmatter(raw: &[u8], path: &Path) -> Result<Fields> {
  let raw = &raw[..raw.len().min(65_536)];
  if !raw.starts_with(b"---\n") && !raw.starts_with(b"---\r\n") {
    return Err(rule_error(path, "entry is missing frontmatter"));
  }
  let opening = if raw.starts_with(b"---\r\n") { 5 } else { 4 };
  let mut offset = opening;
  let mut closing = None;
  for line in raw[opening..].split_inclusive(|byte| *byte == b'\n') {
    if line == b"---\n" || line == b"---\r\n" {
      closing = Some(offset);
      break;
    }
    offset += line.len();
  }
  let closing =
    closing.ok_or_else(|| rule_error(path, "frontmatter exceeds the 65536-byte limit or is unterminated"))?;
  let text = std::str::from_utf8(&raw[opening..closing]).map_err(|source| Error::Utf8 {
    path: path.to_owned(),
    source,
  })?;
  let header: Vec<String> = text.lines().map(str::to_owned).collect();
  let mut metadata = BTreeMap::new();
  for line in &header {
    if line.trim().is_empty() || line.trim_start().starts_with('#') || line.starts_with(char::is_whitespace) {
      continue;
    }
    let (key, value) = line
      .split_once(':')
      .ok_or_else(|| rule_error(path, "invalid top-level frontmatter key"))?;
    if key.is_empty()
      || !key.as_bytes()[0].is_ascii_alphabetic() && !key.starts_with('_')
      || !key.bytes().all(|c| c.is_ascii_alphanumeric() || b"_-".contains(&c))
    {
      return Err(rule_error(path, "invalid top-level frontmatter key"));
    }
    if metadata.insert(key.to_owned(), scalar(value)).is_some() {
      return Err(rule_error(path, &format!("duplicate frontmatter key: {key}")));
    }
  }
  Ok(Fields {
    metadata,
    lines: header,
  })
}
