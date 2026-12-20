use {
  super::{
    common::{
      AREA_CHOICES,
      MAX_CATALOG_BYTES,
      MAX_CATALOG_SOURCE_BYTES,
      MAX_DESCRIPTION_BYTES,
      MAX_ID_BYTES,
      MAX_PATH_BYTES,
      MAX_RESULTS,
      MAX_TREE_ENTRIES,
      SECRET_PATTERNS,
      SKILL_LIST_FIELDS,
      SelResult,
      err,
      err_source,
      re_full,
      rel_posix,
    },
    fields::Fields,
  },
  crate::__internal::prelude::*,
};

macros::export_module!(skills::select);

fn rel(path: &Path, vault: &Path) -> String {
  rel_posix(path, vault)
}

fn str_entry(map: &mut Map<String, Value>, key: &str, value: &str) {
  map.insert(key.to_owned(), Value::String(value.to_owned()));
}

fn check_path(path: &Path, vault: &Path, entry_id: &str) -> SelResult<String> {
  let entry_path = rel(path, vault);
  if entry_path.contains('\\') {
    return Err(err(format!("active skill {entry_id} path is not a POSIX path")));
  }
  if entry_path.len() > MAX_PATH_BYTES {
    return Err(err(format!("active skill {entry_id} path exceeds the 1024-byte limit")));
  }
  Ok(entry_path)
}
pub(crate) fn validate_active_skill(
  path: &Path,
  fields: &Fields,
  vault: &Path,
  visibility: &str,
) -> SelResult<Option<Map<String, Value>>> {
  let metadata = &fields.metadata;
  let get = |key: &str| metadata.get(key).map_or("", String::as_str);
  if get("type") != "skill" {
    return Err(err(format!(
      "entry under {visibility}/skills is not a skill: {}",
      rel(path, vault)
    )));
  }
  if get("visibility") != visibility {
    return Err(err(format!(
      "skill visibility does not match {visibility}/skills placement: {}",
      rel(path, vault)
    )));
  }
  if !["draft", "active", "deprecated"].contains(&get("status")) {
    return Err(err(format!("skill has an invalid status: {}", rel(path, vault))));
  }
  if !["draft", "active", "superseded", "expired"].contains(&get("lifecycle")) {
    return Err(err(format!("skill has an invalid lifecycle: {}", rel(path, vault))));
  }
  if get("status") != "active" || get("lifecycle") != "active" {
    return Ok(None);
  }
  check_skill_lists(fields)?;
  let title = first_nonempty(fields, &["title", "name"], "active skill has an empty title")?;
  let description = first_nonempty(fields, &["description"], "active skill has an empty description")?;
  check_skill_text(&title, "title")?;
  check_skill_text(&description, "description")?;
  let skill_id = get("id").to_owned();
  if !re_full(r"skill-[a-z0-9]+(?:-[a-z0-9]+)*", &skill_id) || skill_id.len() > MAX_ID_BYTES {
    return Err(err("active skill has an invalid or oversized ID"));
  }
  let version = get("version").to_owned();
  if !re_full(r"[1-9][0-9]*", &version) {
    return Err(err(format!("active skill {skill_id} has an invalid version")));
  }
  let entry_path = check_path(path, vault, &skill_id)?;
  let mut map = Map::new();
  str_entry(&mut map, "id", &skill_id);
  str_entry(&mut map, "title", &title);
  str_entry(&mut map, "description", &description);
  str_entry(&mut map, "version", &version);
  str_entry(&mut map, "path", &entry_path);
  Ok(Some(map))
}
fn check_skill_lists(fields: &Fields) -> SelResult<()> {
  for name in SKILL_LIST_FIELDS {
    match fields.lists.get(name) {
      Some(items) if items.iter().all(|item| !item.is_empty()) => {}
      _ => return Err(err(format!("active skill {name} must be a list of strings"))),
    }
  }
  for name in fields.lists.keys() {
    if !["tags", "tools", "agents", "secrets"].contains(&name.as_str()) {
      return Err(err(format!("active skill contains an unsupported list field: {name}")));
    }
  }
  if let Some(items) = fields.lists.get("tags")
    && items.iter().any(std::string::String::is_empty)
  {
    return Err(err("active skill tags must be a list of strings"));
  }
  Ok(())
}

fn first_nonempty(fields: &Fields, keys: &[&str], message: &str) -> SelResult<String> {
  for key in keys {
    let value = fields.get(key);
    if !value.is_empty() {
      return Ok(value.to_owned());
    }
  }
  Err(err(message))
}

fn check_skill_text(text: &str, label: &str) -> SelResult<()> {
  if text.len() > MAX_DESCRIPTION_BYTES {
    return Err(err(format!("active skill {label} exceeds the 512-byte limit")));
  }
  for pattern in SECRET_PATTERNS {
    if regex::Regex::new(pattern).is_ok_and(|re| re.is_match(text)) {
      return Err(err(format!("active skill {label} contains a secret-like value")));
    }
  }
  Ok(())
}
pub(crate) fn validate_active_rule(
  path: &Path,
  fields: &Fields,
  vault: &Path,
  visibility: &str,
) -> SelResult<Option<Map<String, Value>>> {
  let get = |key: &str| fields.get(key);
  if get("type") != "rule" {
    return Err(err(format!(
      "entry under {visibility}/rules is not a rule: {}",
      rel(path, vault)
    )));
  }
  if get("visibility") != visibility {
    return Err(err(format!(
      "rule visibility does not match {visibility}/rules placement: {}",
      rel(path, vault)
    )));
  }
  if !["draft", "active", "superseded", "expired"].contains(&get("lifecycle")) {
    return Err(err(format!("rule has an invalid lifecycle: {}", rel(path, vault))));
  }
  if get("lifecycle") != "active" {
    return Ok(None);
  }
  let rule_id = get("id").to_owned();
  let summary = get("summary").to_owned();
  let version = get("version").to_owned();
  if !re_full(r"rule-[a-z0-9]+(?:-[a-z0-9]+)*", &rule_id) || rule_id.len() > MAX_ID_BYTES {
    return Err(err("active rule has an invalid or oversized ID"));
  }
  if summary.is_empty() || summary.len() > MAX_DESCRIPTION_BYTES || summary.contains(['\n', '\r']) {
    return Err(err(format!("active rule {rule_id} has an invalid summary")));
  }
  if !re_full(r"[1-9][0-9]*", &version) {
    return Err(err(format!("active rule {rule_id} has an invalid version")));
  }
  let entry_path = check_path(path, vault, &rule_id)?;
  let mut map = Map::new();
  str_entry(&mut map, "id", &rule_id);
  str_entry(&mut map, "title", &summary);
  str_entry(&mut map, "description", &summary);
  str_entry(&mut map, "version", &version);
  str_entry(&mut map, "path", &entry_path);
  str_entry(&mut map, "type", "rule");
  str_entry(&mut map, "scope", get("scope"));
  str_entry(&mut map, "always", get("always"));
  str_entry(&mut map, "enforced_by", get("enforced_by"));
  Ok(Some(map))
}
pub(crate) fn validate_active_memory(
  path: &Path,
  fields: &Fields,
  vault: &Path,
  visibility: &str,
) -> SelResult<Option<Map<String, Value>>> {
  let entry_type = fields.get("type").to_owned();
  if !["fact", "preference", "decision", "project", "person", "procedure"].contains(&entry_type.as_str()) {
    return Err(err(format!(
      "entry under {visibility}/memory has an unsupported type: {}",
      rel(path, vault)
    )));
  }
  if fields.get("visibility") != visibility {
    return Err(err(format!(
      "memory entry visibility does not match {visibility}/memory placement: {}",
      rel(path, vault)
    )));
  }
  let entry_id = fields.get("id").to_owned();
  let summary = fields.get("summary").to_owned();
  let version = if fields.get("version").is_empty() {
    "1".to_owned()
  } else {
    fields.get("version").to_owned()
  };
  if entry_id.is_empty() || entry_id.len() > MAX_ID_BYTES {
    return Err(err(format!(
      "active memory entry {} has an invalid or oversized ID",
      rel(path, vault)
    )));
  }
  if summary.is_empty() || summary.len() > MAX_DESCRIPTION_BYTES || summary.contains(['\n', '\r']) {
    return Err(err(format!("active memory entry {entry_id} has an invalid summary")));
  }
  let entry_path = check_path(path, vault, &entry_id)?;
  let mut map = Map::new();
  str_entry(&mut map, "id", &entry_id);
  str_entry(&mut map, "title", &summary);
  str_entry(&mut map, "description", &summary);
  str_entry(&mut map, "version", &version);
  str_entry(&mut map, "path", &entry_path);
  str_entry(&mut map, "type", &entry_type);
  Ok(Some(map))
}
fn is_symlink(path: &Path) -> bool {
  std::fs::symlink_metadata(path).is_ok_and(|m| m.file_type().is_symlink())
}

fn validate_select_args(
  skill_id: Option<&str>,
  skill_path: Option<&str>,
  visibility: &str,
  area: &str,
  version: Option<&str>,
) -> SelResult<()> {
  if api::Visibility::try_parse(visibility).is_err() {
    return Err(err("skill visibility must be public, internal, or private"));
  }
  if !AREA_CHOICES.contains(&area) {
    return Err(err(format!("area must be one of {}", AREA_CHOICES.join(", "))));
  }
  if skill_id.is_some() && skill_path.is_some() {
    return Err(err("skill id and path filters cannot be combined"));
  }
  if version.is_some() && skill_id.is_none() {
    return Err(err("version requires an exact skill id"));
  }
  if let Some(skill_id) = skill_id {
    if skill_id.len() > MAX_ID_BYTES || !re_full(r"(?:skill|rule)-[a-z0-9]+(?:-[a-z0-9]+)*", skill_id) {
      return Err(err("skill id must be a bounded lowercase skill or rule identifier"));
    }
    check_area_prefix(skill_id, area)?;
  }
  if let Some(version) = version
    && (!re_full(r"[1-9][0-9]*", version) || version.len() > MAX_ID_BYTES)
  {
    return Err(err("version must be a positive integer"));
  }
  if let Some(skill_path) = skill_path {
    check_skill_path(skill_path, visibility, area)?;
  }
  Ok(())
}

fn check_area_prefix(skill_id: &str, area: &str) -> SelResult<()> {
  if area == "skills" && !skill_id.starts_with("skill-") {
    return Err(err("skill id must start with skill- for area skills"));
  }
  if area == "rules" && !skill_id.starts_with("rule-") {
    return Err(err("skill id must start with rule- for area rules"));
  }
  if area == "memory"
    && !["fact-", "preference-", "decision-", "project-", "person-", "procedure-"]
      .iter()
      .any(|prefix| skill_id.starts_with(prefix))
  {
    return Err(err(
      "skill id must start with a memory entry type prefix for area memory",
    ));
  }
  Ok(())
}

#[allow(clippy::case_sensitive_file_extension_comparisons)]
fn check_skill_path(skill_path: &str, visibility: &str, area: &str) -> SelResult<()> {
  let prefix = format!("{visibility}/{area}/");
  let name = skill_path.strip_prefix(&prefix).unwrap_or("");
  if !skill_path.starts_with(&prefix) || !name.ends_with(".md") || name.contains('/') || name == ".md" || name == "..md"
  {
    return Err(err(format!(
      "skill path must name a standalone {visibility}/{area} entry"
    )));
  }
  Ok(())
}
/// Vault visibility from which entries may be selected.
pub enum Visibility {
  /// Entries published for public use.
  Public,
  /// Entries available to the repository's agents.
  Internal,
  /// Entries that must remain private.
  Private,
}

impl std::fmt::Debug for Visibility {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    f.write_str(self.as_str())
  }
}

impl PartialEq for Visibility {
  fn eq(&self, other: &Self) -> bool {
    self.as_str() == other.as_str()
  }
}

impl Eq for Visibility {}

impl Visibility {
  const fn as_str(&self) -> &'static str {
    match self {
      Self::Public => "public",
      Self::Internal => "internal",
      Self::Private => "private",
    }
  }
}

/// Top-level vault area containing entries.
pub enum Area {
  /// Reusable skills.
  Skills,
  /// Scoped and unscoped rules.
  Rules,
  /// Memory records.
  Memory,
}

impl std::fmt::Debug for Area {
  fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
    f.write_str(self.as_str())
  }
}

impl PartialEq for Area {
  fn eq(&self, other: &Self) -> bool {
    self.as_str() == other.as_str()
  }
}

impl Eq for Area {}

impl Area {
  const fn as_str(&self) -> &'static str {
    match self {
      Self::Skills => "skills",
      Self::Rules => "rules",
      Self::Memory => "memory",
    }
  }
}

/// Filters and output options for selecting skill, rule, or memory records.
pub struct SelectionRequest<'a> {
  /// Root of the vault being scanned.
  pub vault_root: &'a Path,
  /// Include validated normalized record fields in each result.
  pub include_record: bool,
  /// Optional record ID filter.
  pub skill_id: Option<&'a str>,
  /// Optional vault-relative path filter.
  pub skill_path: Option<&'a str>,
  /// Include inactive source entries in catalog mode.
  pub catalog: bool,
  /// Vault visibility to scan.
  pub visibility: Visibility,
  /// Vault area to scan.
  pub area: Area,
  /// Optional version filter.
  pub version: Option<&'a str>,
}

/// Selects matching entries, rejecting malformed active records and symlinks.
///
/// # Errors
///
/// Returns an error when a selected entry is invalid, inaccessible, or unsafe.
pub fn select_skills(request: &SelectionRequest<'_>) -> SelResult<Vec<Value>> {
  let SelectionRequest {
    vault_root,
    include_record,
    skill_id,
    skill_path,
    catalog,
    visibility,
    area,
    version,
  } = request;
  let visibility = visibility.as_str();
  let area = area.as_str();
  validate_select_args(*skill_id, *skill_path, visibility, area, *version)?;
  if is_symlink(vault_root) {
    return Err(err("vault root must not be a symlink"));
  }
  let vault = vault_root
    .canonicalize()
    .map_err(|source| err_source("cannot resolve vault", source))?;
  if !vault.is_dir() {
    return Err(err("vault root must name an existing directory"));
  }
  let visibility_root = vault.join(visibility);
  let area_root = vault.join(visibility).join(area);
  if is_symlink(&visibility_root) || is_symlink(&area_root) {
    return Err(err(format!("{visibility} {area} path must not contain symlinks")));
  }
  if std::fs::symlink_metadata(&visibility_root).is_ok() && !visibility_root.is_dir() {
    return Err(err(format!("{visibility} path must be a directory")));
  }
  if std::fs::symlink_metadata(&area_root).is_err() {
    return Ok(Vec::new());
  }
  if !area_root.is_dir() {
    return Err(err(format!("{visibility} {area} path must be a directory")));
  }
  let paths = collect_paths(&area_root, &vault, visibility, area)?;
  process_paths(
    &paths,
    &vault,
    visibility,
    area,
    *include_record,
    *skill_id,
    *skill_path,
    *catalog,
    *version,
  )
}
fn collect_paths(area_root: &Path, vault: &Path, visibility: &str, area: &str) -> SelResult<Vec<PathBuf>> {
  let mut paths: Vec<PathBuf> = Vec::new();
  let mut visited = 0usize;
  let entries = std::fs::read_dir(area_root).map_err(|source| err_source("cannot read area", source))?;
  for entry in entries {
    let entry = entry.map_err(|source| err_source("cannot read area entry", source))?;
    visited += 1;
    if visited > MAX_TREE_ENTRIES {
      return Err(err(format!(
        "{visibility} {area} tree exceeds the {MAX_TREE_ENTRIES}-entry scan limit"
      )));
    }
    let path = entry.path();
    if path.is_symlink() {
      return Err(err(format!(
        "refusing to read a symlinked {visibility} {area} path: {}",
        rel(&path, vault)
      )));
    }
    if path.is_dir() {
      continue;
    }
    if !path.is_file() || path.extension().is_none_or(|ext| ext != "md") {
      continue;
    }
    let resolved = path
      .canonicalize()
      .map_err(|source| err_source("cannot resolve entry", source))?;
    if !resolved.starts_with(vault) {
      return Err(err(format!(
        "{visibility} {area} entry resolves outside the selected vault: {}",
        rel(&path, vault)
      )));
    }
    paths.push(path);
  }
  paths.sort();
  Ok(paths)
}
#[allow(clippy::too_many_arguments)]
fn process_paths(
  paths: &[PathBuf],
  vault: &Path,
  visibility: &str,
  area: &str,
  include_record: bool,
  skill_id: Option<&str>,
  skill_path: Option<&str>,
  catalog: bool,
  version: Option<&str>,
) -> SelResult<Vec<Value>> {
  let mut results: Vec<Map<String, Value>> = Vec::new();
  let mut id_counts: HashMap<String, usize> = HashMap::new();
  let mut catalog_source_bytes = 0usize;
  for path in paths {
    let raw = if catalog {
      Some(read_catalog_source(path, &mut catalog_source_bytes, area)?)
    } else {
      None
    };
    let fields = super::fields::parse_fields(path, raw.as_deref())?;
    let selected = dispatch_validate(path, &fields, vault, visibility, area)?;
    match selected {
      None => {
        if catalog {
          push_inactive(&mut results, path, vault, raw.as_deref());
        }
        continue;
      }
      Some(mut selected) => {
        if !apply_filters(
          &mut selected,
          &fields,
          path,
          area,
          include_record,
          skill_id,
          skill_path,
          version,
        )? {
          count_id(&mut id_counts, &selected, version);
          continue;
        }
        count_id(&mut id_counts, &selected, version);
        if catalog {
          selected.insert("active".to_owned(), Value::Bool(true));
          insert_source_bytes(&mut selected, raw.as_deref());
        }
        results.push(selected);
      }
    }
    if !catalog && results.len() > MAX_RESULTS {
      return Err(err(format!(
        "more than 50 active {visibility} {area} entries match; no partial list was returned"
      )));
    }
  }
  check_duplicates(&id_counts, &results, skill_id, skill_path, version, visibility, area)?;
  Ok(results.into_iter().map(Value::Object).collect())
}
fn dispatch_validate(
  path: &Path,
  fields: &Fields,
  vault: &Path,
  visibility: &str,
  area: &str,
) -> SelResult<Option<Map<String, Value>>> {
  match area {
    "skills" => validate_active_skill(path, fields, vault, visibility),
    "rules" => validate_active_rule(path, fields, vault, visibility),
    _ => validate_active_memory(path, fields, vault, visibility),
  }
}

#[allow(clippy::too_many_arguments)]
fn apply_filters(
  selected: &mut Map<String, Value>,
  fields: &Fields,
  _path: &Path,
  area: &str,
  include_record: bool,
  skill_id: Option<&str>,
  skill_path: Option<&str>,
  version: Option<&str>,
) -> SelResult<bool> {
  let id = selected.get("id").and_then(Value::as_str).unwrap_or("");
  let selected_version = selected.get("version").and_then(Value::as_str).unwrap_or("");
  let entry_path = selected.get("path").and_then(Value::as_str).unwrap_or("");
  if skill_id.is_some_and(|target| id != target) {
    return Ok(false);
  }
  if version.is_some_and(|target| selected_version != target) {
    return Ok(false);
  }
  if skill_path.is_some_and(|target| entry_path != target) {
    return Ok(false);
  }
  if include_record && area == "skills" {
    let record = super::record::source_record(fields)?;
    selected.insert("source_record".to_owned(), Value::Object(record));
  }
  Ok(true)
}

fn count_id(counts: &mut HashMap<String, usize>, selected: &Map<String, Value>, version: Option<&str>) {
  let id = selected.get("id").and_then(Value::as_str).unwrap_or("").to_owned();
  let key = match version {
    Some(_) => {
      let selected_version = selected.get("version").and_then(Value::as_str).unwrap_or("");
      format!("{id}\0{selected_version}")
    }
    None => id,
  };
  *counts.entry(key).or_default() += 1;
}
fn read_catalog_source(path: &Path, total: &mut usize, area: &str) -> SelResult<Vec<u8>> {
  let limit = (2_000_000usize).min(MAX_CATALOG_SOURCE_BYTES.saturating_sub(*total)) + 1;
  let file = std::fs::File::open(path).map_err(|source| err_source("cannot open catalog entry", source))?;
  let mut buf = Vec::new();
  file
    .take(limit as u64)
    .read_to_end(&mut buf)
    .map_err(|source| err_source("cannot read catalog entry", source))?;
  if buf.len() > 2_000_000 {
    return Err(err(format!("public {area} entry exceeds the source byte limit")));
  }
  *total += buf.len();
  if *total > MAX_CATALOG_SOURCE_BYTES {
    return Err(err(format!(
      "public {area} catalog exceeds its aggregate source byte limit"
    )));
  }
  Ok(buf)
}

fn push_inactive(results: &mut Vec<Map<String, Value>>, path: &Path, vault: &Path, raw: Option<&[u8]>) {
  let mut map = Map::new();
  str_entry(&mut map, "path", &rel(path, vault));
  map.insert("active".to_owned(), Value::Bool(false));
  insert_source_bytes(&mut map, raw);
  results.push(map);
}

fn insert_source_bytes(map: &mut Map<String, Value>, raw: Option<&[u8]>) {
  use base64::{
    Engine as _,
    engine::general_purpose::STANDARD,
  };
  map.insert(
    "source_bytes".to_owned(),
    Value::String(STANDARD.encode(raw.unwrap_or_default())),
  );
}

fn check_duplicates(
  counts: &HashMap<String, usize>,
  results: &[Map<String, Value>],
  skill_id: Option<&str>,
  skill_path: Option<&str>,
  version: Option<&str>,
  visibility: &str,
  area: &str,
) -> SelResult<()> {
  let target_id: Option<String> = match skill_id {
    Some(id) => Some(id.to_owned()),
    None if skill_path.is_some() => results
      .first()
      .and_then(|r| r.get("id"))
      .and_then(Value::as_str)
      .map(ToOwned::to_owned),
    None => None,
  };
  if let Some(target_id) = target_id {
    let key = match version {
      Some(version) => format!("{target_id}\0{version}"),
      None => target_id,
    };
    if counts.get(&key).copied().unwrap_or(0) > 1 {
      return Err(err(format!(
        "multiple active {visibility} {area} entries have the requested id"
      )));
    }
  }
  Ok(())
}
/// Serializes the full public skill catalog without changing captured source.
///
/// # Errors
///
/// Returns an error if the vault cannot be scanned or an entry exceeds the
/// catalog's source and entry limits.
pub fn catalog_bytes(vault_root: &Path) -> SelResult<Vec<u8>> {
  let request = SelectionRequest {
    vault_root,
    include_record: true,
    skill_id: None,
    skill_path: None,
    catalog: true,
    visibility: Visibility::Public,
    area: Area::Skills,
    version: None,
  };
  let records = select_skills(&request)?;
  let json =
    serde_json::to_string(&Value::Array(records)).map_err(|source| err_source("cannot encode catalog", source))?;
  let mut encoded = ascii_escape(&json).into_bytes();
  encoded.push(b'\n');
  if encoded.len() > MAX_CATALOG_BYTES {
    return Err(err("public skill catalog exceeds its byte limit"));
  }
  Ok(encoded)
}

fn ascii_escape(text: &str) -> String {
  use std::fmt::Write as _;
  let mut out = String::with_capacity(text.len());
  for character in text.chars() {
    let code = character as u32;
    if code <= 0x7f {
      out.push(character);
    } else if code <= 0xffff {
      let _ = write!(out, "\\u{code:04x}");
    } else {
      let value = code - 0x1_0000;
      let high = 0xd800 + (value >> 10);
      let low = 0xdc00 + (value & 0x3ff);
      let _ = write!(out, "\\u{high:04x}\\u{low:04x}");
    }
  }
  out
}
