use {
  super::common::{
    MAX_FRONTMATTER_BYTES,
    SelResult,
    err,
    err_source,
    re_full,
  },
  crate::__internal::prelude::*,
};

#[derive(Default)]
pub struct Fields {
  pub metadata: HashMap<String, String>,
  pub lists: HashMap<String, Vec<String>>,
  pub raw: HashMap<String, String>,
}

impl Fields {
  pub fn get(&self, key: &str) -> &str {
    self.metadata.get(key).map_or("", String::as_str)
  }
}

pub fn scalar(value: &str) -> String {
  let value = value.trim();
  let bytes = value.as_bytes();
  if bytes.len() >= 2 && bytes[0] == bytes[bytes.len() - 1] && (bytes[0] == b'"' || bytes[0] == b'\'') {
    return value[1..value.len() - 1].to_owned();
  }
  value.to_owned()
}
pub fn is_yaml_non_string(value: &str) -> bool {
  let lower = value.to_lowercase();
  lower == "null"
    || lower == "true"
    || lower == "false"
    || lower == "yes"
    || lower == "no"
    || lower == "on"
    || lower == "off"
    || lower == "y"
    || lower == "n"
    || lower == "~"
    || re_full(r"[-+]?[0-9][0-9_]*", &lower)
    || re_full(r"[-+]?0[b][01_]+", &lower)
    || re_full(r"[-+]?0[o][0-7_]+", &lower)
    || re_full(r"[-+]?0[x][0-9a-f_]+", &lower)
    || re_full(r"[-+]?([0-9][0-9_]*\.[0-9_]*|\.[0-9][0-9_]*)([eE][-+]?[0-9]+)?", value)
    || re_full(r"[-+]?[0-9][0-9_]*[eE][-+]?[0-9]+", value)
    || re_full(r"[-+]?\.(inf|nan)", &lower)
}

pub fn yaml_string(value: &str) -> SelResult<String> {
  let value = value.trim();
  let bytes = value.as_bytes();
  if bytes.len() >= 2 && bytes[0] == bytes[bytes.len() - 1] && (bytes[0] == b'"' || bytes[0] == b'\'') {
    if bytes[0] == b'"' {
      return yaml_double_quoted(value, bytes);
    }
    return yaml_single_quoted(value);
  }
  yaml_plain(value)
}
fn yaml_double_quoted(value: &str, bytes: &[u8]) -> SelResult<String> {
  let invalid = || err("skill list contains an invalid double-quoted string");
  let mut index = 1usize;
  while index < bytes.len() - 1 {
    if bytes[index] == b'\\' {
      index += 1;
      if index >= bytes.len() - 1 {
        return Err(invalid());
      }
      let escape = bytes[index] as char;
      match escape {
        '0' | 'a' | 'b' | 't' | 'n' | 'v' | 'f' | 'r' | 'e' | ' ' | '"' | '\\' | 'N' | '_' | 'L' | 'P' => {
          index += 1;
        }
        'x' | 'u' | 'U' => {
          let digits = match escape {
            'x' => 2,
            'u' => 4,
            _ => 8,
          };
          let end = index + digits + 1;
          if end >= bytes.len() || !value[index + 1..end].chars().all(|c| c.is_ascii_hexdigit()) {
            return Err(invalid());
          }
          index = end;
        }
        _ => return Err(invalid()),
      }
      continue;
    }
    if bytes[index] == b'"' {
      return Err(invalid());
    }
    index += 1;
  }
  Ok(value[1..value.len() - 1].to_owned())
}

fn yaml_single_quoted(value: &str) -> SelResult<String> {
  let inner = &value[1..value.len() - 1];
  let bytes = inner.as_bytes();
  let mut index = 0usize;
  while index < bytes.len() {
    if bytes[index] == b'\'' {
      if index + 1 >= bytes.len() || bytes[index + 1] != b'\'' {
        return Err(err("skill list contains an invalid single-quoted string"));
      }
      index += 2;
    } else {
      index += 1;
    }
  }
  Ok(inner.replace("''", "'"))
}
fn yaml_plain(value: &str) -> SelResult<String> {
  if !re_full(r"[A-Za-z0-9_.*?/!+@-]+", value) {
    return Err(err("skill list contains an unsupported unquoted value"));
  }
  if is_yaml_non_string(value) {
    return Err(err("skill list values that YAML reads as non-strings must be quoted"));
  }
  Ok(value.to_owned())
}

pub fn split_list(value: &str) -> SelResult<Vec<String>> {
  let value = value.trim();
  if !value.starts_with('[') || !value.ends_with(']') {
    return Err(err("skill tools, agents, and secrets must be string lists"));
  }
  let inner = value[1..value.len() - 1].trim();
  if inner.is_empty() {
    return Ok(Vec::new());
  }
  let chars: Vec<(usize, char)> = inner.char_indices().collect();
  let mut items: Vec<String> = Vec::new();
  let mut start = 0usize;
  let mut quote: Option<char> = None;
  let mut index = 0usize;
  while index < chars.len() {
    let (byte_index, character) = chars[index];
    match quote {
      Some('"') if character == '\\' => index += 1,
      Some('\'') if character == '\'' && index + 1 < chars.len() && chars[index + 1].1 == '\'' => index += 1,
      Some(q) if character == q => quote = None,
      None if character == '"' || character == '\'' => quote = Some(character),
      _ if character == ',' && quote.is_none() => {
        items.push(yaml_string(&inner[start..byte_index])?);
        start = byte_index + character.len_utf8();
      }
      _ => {}
    }
    index += 1;
  }
  if quote.is_some() {
    return Err(err("skill list contains an unterminated quoted value"));
  }
  items.push(yaml_string(&inner[start..])?);
  if items.iter().any(std::string::String::is_empty) {
    return Err(err("skill list entries must not be empty"));
  }
  Ok(items)
}
pub fn metadata_string(value: &str) -> SelResult<String> {
  let value = value.trim();
  if value.starts_with('"') || value.starts_with('\'') {
    return yaml_string(value).map_err(|error| err_source("skill title and description must be YAML strings", error));
  }
  if value.starts_with('[') || value.starts_with('{') || is_yaml_non_string(value) {
    return Err(err("skill title and description must be YAML strings"));
  }
  Ok(value.to_owned())
}

pub fn encode_publications(value: &serde_json::Value) -> SelResult<String> {
  let items = value
    .as_array()
    .ok_or_else(|| err("skill published field must be a list of publication mappings"))?;
  let required: HashSet<&str> = ["target", "url", "published_at", "source_version"]
    .into_iter()
    .collect();
  for item in items {
    let object = item.as_object();
    let valid = object.is_some_and(|object| {
      object.keys().map(String::as_str).collect::<HashSet<_>>() == required
        && object
          .values()
          .all(|member| member.as_str().is_some_and(|text| !text.is_empty()))
    });
    if !valid {
      return Err(err(
        "skill published field must contain complete string publication mappings",
      ));
    }
  }
  serde_json::to_string(value).map_err(|source| err_source("cannot encode publications", source))
}
fn find_closing(raw: &[u8]) -> Option<usize> {
  if raw.len() < 4 {
    return None;
  }
  for index in 0..=raw.len() - 4 {
    if raw[index] == b'\n' && &raw[index + 1..index + 4] == b"---" {
      let rest = &raw[index + 4..];
      if rest.starts_with(b"\n") || rest.starts_with(b"\r\n") {
        return Some(if index > 0 && raw[index - 1] == b'\r' {
          index - 1
        } else {
          index
        });
      }
    }
  }
  None
}

pub fn parse_fields(path: &Path, captured: Option<&[u8]>) -> SelResult<Fields> {
  if path.is_symlink() {
    return Err(err(format!(
      "refusing to read a symlinked skill entry: {}",
      path.display()
    )));
  }
  let raw: Vec<u8> = if let Some(captured) = captured {
    captured[..captured.len().min(MAX_FRONTMATTER_BYTES)].to_vec()
  } else {
    let file = std::fs::File::open(path).map_err(|source| err_source("cannot open skill entry", source))?;
    let mut buf = Vec::new();
    file
      .take(MAX_FRONTMATTER_BYTES as u64)
      .read_to_end(&mut buf)
      .map_err(|source| err_source("cannot read skill entry", source))?;
    buf
  };
  if !(raw.starts_with(b"---\n") || raw.starts_with(b"---\r\n")) {
    return Err(err("skill entry is missing frontmatter"));
  }
  let closing = find_closing(&raw).ok_or_else(|| err("skill frontmatter is unterminated"))?;
  let header = String::from_utf8(raw[..closing].to_vec())
    .map_err(|source| err_source("skill frontmatter is not valid UTF-8", source))?;
  let mut out = Fields::default();
  parse_header_lines(&header, &mut out)?;
  Ok(out)
}
fn finish_published(
  out: &mut Fields,
  records: &mut Vec<HashMap<String, String>>,
  current: &mut Option<HashMap<String, String>>,
) -> SelResult<()> {
  if let Some(record) = current.take() {
    records.push(record);
  }
  if records.is_empty() {
    return Err(err(
      "skill published field must contain at least one publication mapping or []",
    ));
  }
  let value = serde_json::Value::Array(
    records
      .iter()
      .map(|record| {
        serde_json::Value::Object(
          record
            .iter()
            .map(|(k, v)| (k.clone(), serde_json::Value::String(v.clone())))
            .collect(),
        )
      })
      .collect(),
  );
  let encoded = encode_publications(&value)?;
  out.raw.insert("published".to_owned(), encoded);
  Ok(())
}

fn parse_header_lines(header: &str, out: &mut Fields) -> SelResult<()> {
  let mut state = ParseState::default();
  for line in header.lines().skip(1) {
    if line.trim().is_empty() || line.trim_start().starts_with('#') {
      continue;
    }
    parse_line(line, out, &mut state)?;
  }
  if state.published_block {
    finish_published(out, &mut state.published_records, &mut state.published_current)?;
  }
  if let Some(field) = &state.block_list.clone()
    && out.lists.get(field).is_none_or(std::vec::Vec::is_empty)
  {
    return Err(err(format!(
      "skill {field} block list is empty; use [] for an empty list"
    )));
  }
  Ok(())
}
#[derive(Default)]
struct ParseState {
  seen: HashSet<String>,
  block_list: Option<String>,
  list_field: Option<String>,
  published_block: bool,
  published_records: Vec<HashMap<String, String>>,
  published_current: Option<HashMap<String, String>>,
}

fn parse_line(line: &str, out: &mut Fields, state: &mut ParseState) -> SelResult<()> {
  let first = line.chars().next().unwrap_or(' ');
  if state.published_block && !first.is_whitespace() {
    finish_published(out, &mut state.published_records, &mut state.published_current)?;
    state.published_block = false;
  }
  if first.is_whitespace() {
    return parse_indented(line, out, state);
  }
  parse_top_level(line, out, state)
}

fn parse_indented(line: &str, out: &mut Fields, state: &mut ParseState) -> SelResult<()> {
  if state.published_block {
    return parse_published_line(line, state);
  }
  if let Some(field) = &state.block_list.clone()
    && Regex::new(r"^  -[ \t]+[^ \t]").is_ok_and(|re| re.is_match(line))
  {
    let stripped = Regex::new(r"^  -[ \t]+").map_or_else(
      |_| line.trim_start().trim_start_matches('-').trim_start().to_owned(),
      |re| re.replace(line, "").into_owned(),
    );
    let item = yaml_string(&stripped)?;
    if item.is_empty() {
      return Err(err(format!("skill {field} list entries must not be empty")));
    }
    out.lists.entry(field.clone()).or_default().push(item);
    return Ok(());
  }
  if state.block_list.is_some() || state.list_field.is_some() {
    let field = state
      .block_list
      .clone()
      .or_else(|| state.list_field.clone())
      .unwrap_or_default();
    return Err(err(format!("skill {field} list has an unsupported line")));
  }
  Ok(())
}
fn parse_published_line(line: &str, state: &mut ParseState) -> SelResult<()> {
  let item_re = Regex::new(r"^  -[ \t]+([A-Za-z_][A-Za-z0-9_-]*):[ \t]*(.*)$")
    .map_err(|source| err_source("invalid publication pattern", source))?;
  let member_re = Regex::new(r"^    ([A-Za-z_][A-Za-z0-9_-]*):[ \t]*(.*)$")
    .map_err(|source| err_source("invalid publication member pattern", source))?;
  let caps = if let Some(caps) = item_re.captures(line) {
    if let Some(record) = state.published_current.take() {
      state.published_records.push(record);
    }
    state.published_current = Some(HashMap::new());
    caps
  } else if let Some(caps) = member_re.captures(line) {
    if state.published_current.is_none() {
      return Err(err("skill published field has an unsupported mapping line"));
    }
    caps
  } else {
    return Err(err("skill published field has an unsupported mapping line"));
  };
  let key = caps.get(1).map_or("", |m| m.as_str()).to_owned();
  let value = caps.get(2).map_or("", |m| m.as_str());
  let allowed = ["target", "url", "published_at", "source_version"].contains(&key.as_str());
  let current = state.published_current.as_mut().expect("published current");
  if !allowed || current.contains_key(&key) {
    return Err(err("skill published field has an invalid or duplicate mapping key"));
  }
  let parsed = metadata_string(value)?;
  current.insert(key, parsed);
  Ok(())
}
fn parse_top_level(line: &str, out: &mut Fields, state: &mut ParseState) -> SelResult<()> {
  if let Some(field) = &state.block_list.clone()
    && out.lists.get(field).is_none_or(std::vec::Vec::is_empty)
  {
    return Err(err(format!(
      "skill {field} block list is empty; use [] for an empty list"
    )));
  }
  state.block_list = None;
  state.list_field = None;
  let (key, value) = line
    .split_once(':')
    .ok_or_else(|| err("skill frontmatter contains an invalid top-level field"))?;
  if !re_full(r"[A-Za-z_][A-Za-z0-9_-]*", key) {
    return Err(err("skill frontmatter contains an invalid top-level field"));
  }
  if !state.seen.insert(key.to_owned()) {
    return Err(err(format!("skill frontmatter contains a duplicate field: {key}")));
  }
  let value = value.trim();
  if ["tools", "agents", "secrets", "tags"].contains(&key) {
    state.list_field = Some(key.to_owned());
    if value.starts_with('[') {
      out.lists.insert(key.to_owned(), split_list(value)?);
    } else if value.is_empty() {
      out.lists.insert(key.to_owned(), Vec::new());
      state.block_list = Some(key.to_owned());
    } else {
      return Err(err(format!("skill {key} must be a string list")));
    }
  } else if key == "published" {
    parse_published_field(value, out, state)?;
  } else {
    let parsed = if key == "title" || key == "description" {
      metadata_string(value)?
    } else {
      scalar(value)
    };
    out.metadata.insert(key.to_owned(), parsed);
    out.raw.insert(key.to_owned(), value.to_owned());
  }
  Ok(())
}

fn parse_published_field(value: &str, out: &mut Fields, state: &mut ParseState) -> SelResult<()> {
  if value == "[]" {
    out.raw.insert("published".to_owned(), "[]".to_owned());
  } else if value.is_empty() {
    state.published_block = true;
    state.published_current = None;
  } else if value.starts_with('[') {
    let parsed: serde_json::Value = serde_json::from_str(value)
      .map_err(|error| err_source("skill published field must be a list of publication mappings", error))?;
    let encoded = encode_publications(&parsed)?;
    out.raw.insert("published".to_owned(), encoded);
  } else {
    return Err(err("skill published field must be a list of publication mappings"));
  }
  Ok(())
}
