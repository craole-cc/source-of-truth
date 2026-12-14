use {
  super::{
    common::{
      SelResult,
      SkillError,
      err,
      err_source,
      re_full,
    },
    fields::Fields,
  },
  serde_json::{
    Map,
    Value,
  },
};

const SCHEMA_ERROR: &str = "active skill metadata does not match the supported SOT schema";

pub fn source_record(fields: &Fields) -> SelResult<Map<String, Value>> {
  let required = [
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
    "version",
  ];
  for name in required {
    if fields.get(name).is_empty() {
      return Err(err(format!("active skill metadata is missing required field: {name}")));
    }
  }
  let optional = [
    "supersedes",
    "superseded_by",
    "expires",
    "confidence",
    "description",
    "companion",
    "published",
  ];
  let supported: std::collections::HashSet<&str> = required.iter().copied().chain(optional).collect();
  for key in fields.raw.keys() {
    if !supported.contains(key.as_str()) && key != "version" {
      return Err(err(format!(
        "active skill metadata contains an unsupported field: {key}"
      )));
    }
  }
  let version: i64 = fields
    .get("version")
    .parse()
    .map_err(|error| err_source("active skill metadata version must be a positive integer", error))?;
  let string_array = |field: &str| -> Value {
    Value::Array(
      fields
        .lists
        .get(field)
        .map_or_default(|items| items.iter().map(|item| Value::String(item.clone())).collect()),
    )
  };
  let mut record: Map<String, Value> = Map::new();
  for name in required {
    if name != "version" {
      record.insert(name.to_owned(), Value::String(fields.get(name).to_owned()));
    }
  }
  record.insert("version".to_owned(), Value::from(version));
  for field in ["tags", "tools", "agents", "secrets"] {
    record.insert(field.to_owned(), string_array(field));
  }
  add_optional_fields(fields, &mut record)?;
  validate_source_record(&record)?;
  Ok(record)
}
fn add_optional_fields(fields: &Fields, record: &mut Map<String, Value>) -> SelResult<()> {
  for name in ["companion", "superseded_by", "expires"] {
    if !fields.get(name).is_empty() {
      record.insert(name.to_owned(), Value::String(fields.get(name).to_owned()));
    }
  }
  if fields.raw.contains_key("supersedes") {
    let items = super::fields::split_list(&fields.raw["supersedes"])?;
    record.insert(
      "supersedes".to_owned(),
      Value::Array(items.into_iter().map(Value::String).collect()),
    );
  }
  if let Some(raw) = fields.raw.get("confidence") {
    let confidence: f64 = raw
      .parse()
      .map_err(|error| err_source("active skill metadata confidence must be a number from 0 to 1", error))?;
    if !confidence.is_finite() || !(0.0..=1.0).contains(&confidence) {
      return Err(err("active skill metadata confidence must be a number from 0 to 1"));
    }
    record.insert(
      "confidence".to_owned(),
      serde_json::Number::from_f64(confidence)
        .map(Value::Number)
        .ok_or_else(|| err("active skill metadata confidence must be a number from 0 to 1"))?,
    );
  }
  if let Some(raw) = fields.raw.get("published") {
    let published: Value = serde_json::from_str(raw)
      .map_err(|error| err_source("skill published field must be a list of publication mappings", error))?;
    record.insert("published".to_owned(), published);
  }
  Ok(())
}

fn schema_err() -> SkillError {
  err(SCHEMA_ERROR)
}

fn record_str(record: &Map<String, Value>, key: &str) -> SelResult<String> {
  record
    .get(key)
    .and_then(Value::as_str)
    .map(ToOwned::to_owned)
    .ok_or_else(schema_err)
}
pub fn validate_source_record(record: &Map<String, Value>) -> SelResult<()> {
  let id = record_str(record, "id")?;
  if !id.starts_with("skill-") {
    return Err(schema_err());
  }
  let visibility = record_str(record, "visibility")?;
  validate_sot(record, &id, &visibility)
}

fn validate_sot(record: &Map<String, Value>, id: &str, visibility: &str) -> SelResult<()> {
  const REQUIRED: [&str; 15] = [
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
  const OPTIONAL: [&str; 5] = ["supersedes", "superseded_by", "expires", "confidence", "published"];
  let keys: std::collections::HashSet<&str> = record.keys().map(String::as_str).collect();
  let allowed: std::collections::HashSet<&str> =
    REQUIRED.iter().copied().chain(OPTIONAL).chain(["companion"]).collect();
  if !REQUIRED.iter().all(|key| keys.contains(key)) || !keys.is_subset(&allowed) {
    return Err(schema_err());
  }
  check_string_fields(record)?;
  check_identity(record, id, visibility)?;
  check_lists_and_version(record)?;
  check_optional_fields(record)?;
  Ok(())
}
fn check_string_fields(record: &Map<String, Value>) -> SelResult<()> {
  for key in [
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
  ] {
    if !record.get(key).is_some_and(Value::is_string) {
      return Err(schema_err());
    }
  }
  Ok(())
}

fn check_identity(record: &Map<String, Value>, id: &str, visibility: &str) -> SelResult<()> {
  const IDENTIFIERS: [&str; 6] = ["cursor", "claude-code", "codex", "hermes", "pi", "manual"];
  if record_str(record, "type")? != "skill" || record_str(record, "visibility")? != visibility {
    return Err(schema_err());
  }
  let name = id.strip_prefix("skill-").unwrap_or("");
  if id != format!("skill-{name}") || !re_full(r"skill-[a-z0-9]+(?:-[a-z0-9]+)*", id) {
    return Err(schema_err());
  }
  let title = record_str(record, "title")?;
  if title.is_empty() || title.len() > 512 {
    return Err(schema_err());
  }
  for key in ["created", "modified"] {
    if !re_full(r"[0-9]{4}-[0-9]{2}-[0-9]{2}", &record_str(record, key)?) {
      return Err(schema_err());
    }
  }
  if !IDENTIFIERS.contains(&record_str(record, "author")?.as_str())
    || !IDENTIFIERS.contains(&record_str(record, "source_tool")?.as_str())
  {
    return Err(schema_err());
  }
  if !["draft", "active", "superseded", "expired"].contains(&record_str(record, "lifecycle")?.as_str())
    || !["draft", "active", "deprecated"].contains(&record_str(record, "status")?.as_str())
  {
    return Err(schema_err());
  }
  Ok(())
}
fn check_lists_and_version(record: &Map<String, Value>) -> SelResult<()> {
  let version = record.get("version");
  let valid_version = version.is_some_and(|value| {
    value.as_i64().is_some_and(|number| number >= 1) || value.as_u64().is_some_and(|number| number >= 1)
  });
  if !valid_version {
    return Err(schema_err());
  }
  for field in ["tags", "tools", "agents", "secrets"] {
    let valid = record.get(field).and_then(Value::as_array).is_some_and(|items| {
      items
        .iter()
        .all(|item| item.as_str().is_some_and(|text| !text.is_empty()))
    });
    if !valid {
      return Err(schema_err());
    }
  }
  Ok(())
}

fn check_optional_fields(record: &Map<String, Value>) -> SelResult<()> {
  if let Some(value) = record.get("supersedes") {
    let valid = value.as_array().is_some_and(|items| {
      items.iter().all(|item| {
        item
          .as_str()
          .is_some_and(|text| re_full(r"[a-z][a-z0-9]*(?:-[a-z0-9]+)*", text))
      })
    });
    if !valid {
      return Err(schema_err());
    }
  }
  if let Some(value) = record.get("superseded_by")
    && !value
      .as_str()
      .is_some_and(|text| re_full(r"[a-z][a-z0-9]*(?:-[a-z0-9]+)*", text))
  {
    return Err(schema_err());
  }
  if let Some(value) = record.get("expires")
    && !value
      .as_str()
      .is_some_and(|text| re_full(r"[0-9]{4}-[0-9]{2}-[0-9]{2}", text))
  {
    return Err(schema_err());
  }
  check_confidence(record)?;
  check_published(record)?;
  if let Some(value) = record.get("companion")
    && !value
      .as_str()
      .is_some_and(|text| re_full(r"skill-[a-z0-9]+(?:-[a-z0-9]+)*", text))
  {
    return Err(schema_err());
  }
  Ok(())
}
fn check_confidence(record: &Map<String, Value>) -> SelResult<()> {
  if let Some(value) = record.get("confidence") {
    let valid = value.as_f64().is_some_and(|number| (0.0..=1.0).contains(&number));
    if !valid {
      return Err(schema_err());
    }
  }
  Ok(())
}

fn check_published(record: &Map<String, Value>) -> SelResult<()> {
  if let Some(value) = record.get("published") {
    let valid = value
      .as_array()
      .is_some_and(|items| items.iter().all(valid_publication));
    if !valid {
      return Err(schema_err());
    }
  }
  Ok(())
}

fn valid_publication(item: &Value) -> bool {
  let Some(object) = item.as_object() else { return false };
  let required: std::collections::HashSet<&str> = ["target", "url", "published_at", "source_version"]
    .into_iter()
    .collect();
  if object
    .keys()
    .map(String::as_str)
    .collect::<std::collections::HashSet<_>>()
    != required
  {
    return false;
  }
  let fields_ok = object
    .values()
    .all(|member| member.as_str().is_some_and(|text| !text.is_empty()));
  fields_ok
    && object.get("url").and_then(Value::as_str).is_some_and(valid_url)
    && object
      .get("published_at")
      .and_then(Value::as_str)
      .is_some_and(valid_rfc3339)
    && object
      .get("source_version")
      .and_then(Value::as_str)
      .is_some_and(|text| re_full(r"[0-9a-f]{40}", text))
}
pub fn valid_url(value: &str) -> bool {
  if value.chars().any(|c| (c as u32) <= 32 || c as u32 == 127) {
    return false;
  }
  let bytes = value.as_bytes();
  for index in 0..bytes.len() {
    if bytes[index] == b'%' {
      let valid =
        index + 2 < bytes.len() && bytes[index + 1].is_ascii_hexdigit() && bytes[index + 2].is_ascii_hexdigit();
      if !valid {
        return false;
      }
    }
  }
  let Some(colon) = value.find(':') else { return false };
  let scheme = &value[..colon];
  if !re_full(r"[A-Za-z][A-Za-z0-9+.-]*", scheme) {
    return false;
  }
  let rest = &value[colon + 1..];
  if ["http", "https", "ftp"].contains(&scheme.to_lowercase().as_str()) {
    return valid_hierarchical_url(rest);
  }
  !rest.is_empty()
}

fn valid_hierarchical_url(rest: &str) -> bool {
  let Some(authority_and_path) = rest.strip_prefix("//") else {
    return false;
  };
  let authority_end = authority_and_path
    .find(['/', '?', '#'])
    .unwrap_or(authority_and_path.len());
  let authority = &authority_and_path[..authority_end];
  if authority.is_empty() {
    return false;
  }
  let host_port = authority.rsplit('@').next().unwrap_or(authority);
  if let Some(stripped) = host_port.strip_prefix('[') {
    return stripped.find(']').is_some_and(|end| {
      let after = &stripped[end + 1..];
      end > 0 && (after.is_empty() || valid_port(after.strip_prefix(':').unwrap_or("")))
    });
  }
  match host_port.rsplit_once(':') {
    Some((host, port)) => !host.is_empty() && valid_port(port),
    None => !host_port.is_empty(),
  }
}

fn valid_port(port: &str) -> bool {
  !port.is_empty() && port.chars().all(|c| c.is_ascii_digit()) && port.parse::<u32>().is_ok_and(|n| n <= 65_535)
}
pub fn valid_rfc3339(value: &str) -> bool {
  if !re_full(
    r"[0-9]{4}-[0-9]{2}-[0-9]{2}T[0-9]{2}:[0-9]{2}:[0-9]{2}(?:\.[0-9]+)?(?:Z|[+-][0-9]{2}:[0-9]{2})",
    value,
  ) {
    return false;
  }
  let parse2 = |start: usize| value[start..start + 2].parse::<u32>().unwrap_or(u32::MAX);
  let year: u32 = value[0..4].parse().unwrap_or(0);
  let month = parse2(5);
  let day = parse2(8);
  let hour = parse2(11);
  let minute = parse2(14);
  let second = parse2(17);
  if !(1..=12).contains(&month) || hour > 23 || minute > 59 || second > 60 {
    return false;
  }
  if day < 1 || day > days_in_month(year, month) {
    return false;
  }
  let tz_start = value.len() - 6;
  if value.ends_with('Z') {
    return true;
  }
  let offset_hour = value[tz_start + 1..tz_start + 3].parse::<u32>().unwrap_or(u32::MAX);
  let offset_minute = value[tz_start + 4..tz_start + 6].parse::<u32>().unwrap_or(u32::MAX);
  offset_hour <= 23 && offset_minute <= 59
}

const fn days_in_month(year: u32, month: u32) -> u32 {
  match month {
    1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
    4 | 6 | 9 | 11 => 30,
    2 => {
      if (year % 4 == 0 && year % 100 != 0) || year % 400 == 0 {
        29
      } else {
        28
      }
    }
    _ => 0,
  }
}
