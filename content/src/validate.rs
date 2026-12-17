//! Vault-wide validation: the entry contract, walk rules, and helper orchestration.
//!
//! This is the Rust port of the former `build/validate-vault.sh`: it walks the
//! vault's Markdown entries, enforces the frontmatter contract, and invokes the
//! Python skill helpers (`validate-skill-bundles.py`,
//! `check-skill-companion-bodies.py`) as subprocesses. The helpers keep their
//! own port tracks; this module owns everything the shell script owned.

use {
  regex::Regex,
  std::{
    collections::HashMap,
    fmt::Write as _,
    fs,
    path::{
      Path,
      PathBuf,
    },
    process::Command,
    sync::{
      Mutex,
      OnceLock,
    },
  },
};

/// Sorted outcome of validating one vault.
#[derive(Debug)]
pub struct Report {
  /// One message per violation, sorted like the shell validator's output.
  pub violations: Vec<String>,
  /// Bundle records plus walked Markdown files.
  pub entry_count: usize,
}

impl Report {
  /// True when the vault produced no violations.
  #[must_use]
  pub const fn passed(&self) -> bool {
    self.violations.is_empty()
  }

  /// The validator's stdout: the sorted violations plus the count line, or the
  /// single `vault: N entries valid` line when nothing failed.
  #[must_use]
  pub fn render(&self) -> String {
    if self.violations.is_empty() {
      return format!("vault: {} entries valid\n", self.entry_count);
    }
    let mut out = String::new();
    for violation in &self.violations {
      let _ = writeln!(out, "{violation}");
    }
    let _ = writeln!(out, "{} violation(s)", self.violations.len());
    out
  }
}

/// Failure to select the vault root before validation.
#[derive(Debug, thiserror::Error)]
pub enum SelectError {
  /// The vault configuration could not be read or parsed.
  #[error(transparent)]
  Configuration(#[from] configuration::Error),
  /// The selected vault root is not an accessible directory.
  #[error("could not select the vault root {path}: {source}")]
  Canonicalize {
    /// The path that could not be canonicalized.
    path: PathBuf,
    /// The underlying I/O failure.
    #[source]
    source: std::io::Error,
  },
}

/// Failure while validating an already-selected vault.
#[derive(Debug, thiserror::Error)]
pub enum ValidateError {
  /// The vault could not be read during the walk.
  #[error("could not read the vault: {0}")]
  Read(#[from] std::io::Error),
  /// The companion-body helper could not run to completion.
  #[error("skill companion validation failed: helper could not complete")]
  CompanionHelper,
}

/// Selects the vault root the way `toolchain vault-root` does.
///
/// An explicit `--vault-root` wins; otherwise the configuration default
/// resolves (`APP_VAULT_ROOT` → config `default` → `<root>/notes`). The
/// result is canonicalized, matching the shell validator's `cd && pwd -P`.
///
/// # Errors
/// Returns [`SelectError::Configuration`] when the required vault
/// configuration cannot be read, even if `APP_VAULT_ROOT` is set, and
/// [`SelectError::Canonicalize`] when the selected root is not a directory.
pub fn select_vault_root(
  project_root: &Path,
  explicit: Option<&Path>,
  config: Option<&Path>,
) -> Result<PathBuf, SelectError> {
  let selected = match explicit {
    Some(path) => path.to_path_buf(),
    None => configuration::vault::select_vault_with_config(project_root, config)?.path,
  };
  fs::canonicalize(&selected).map_err(|source| SelectError::Canonicalize { path: selected, source })
}

/// Validates every entry in `vault_root`, mirroring `build/validate-vault.sh`.
///
/// `helpers_dir` holds the Python helper scripts, invoked as subprocesses; a
/// failing bundle helper appends a violation and continues, a failing
/// companion helper aborts.
///
/// # Errors
/// Returns an error when the vault cannot be walked or the companion helper
/// fails; bundle-helper failures are violations, not errors.
pub fn validate(vault_root: &Path, helpers_dir: &Path) -> Result<Report, ValidateError> {
  let mut violations: Vec<String> = Vec::new();

  // Public interfaces mount the whole tree: refuse symlinks instead of
  // trusting consumers to enforce the visibility boundary when resolving.
  collect_public_symlinks(vault_root, &mut violations)?;

  let files = walk_markdown(vault_root)?;
  let temp = TempFiles::new()?;

  // Skill bundles: their records feed the entry and id tables.
  let (records, bundle_ok) = run_bundle_helper(vault_root, helpers_dir, &temp.records(), &mut violations);
  if !bundle_ok {
    violations.push("skill bundle validation failed: helper could not complete".to_string());
  }

  let mut entry_lines: Vec<String> = Vec::new();
  let mut ids: Vec<(String, String)> = Vec::new();
  let mut entry_count = 0usize;
  for line in records.lines() {
    entry_count += 1;
    entry_lines.push(line.to_string());
    let fields: Vec<&str> = line.split('\t').collect();
    if fields.len() >= 5 {
      ids.push((fields[0].to_string(), fields[4].to_string()));
    }
  }

  for file in &files {
    entry_count += 1;
    let source = fs::read(file)?;
    let source = String::from_utf8_lossy(&source);
    if let Some((id, entries_line)) = check_entry(file, &source, &mut violations) {
      ids.push((id, file.display().to_string()));
      entry_lines.push(entries_line);
    }
  }

  companion_visibility(&entry_lines, &mut violations);

  let entries_path = temp.write_entries(&entry_lines)?;
  run_companion_helper(&entries_path, helpers_dir, &mut violations)?;

  duplicate_ids(&ids, &mut violations);

  violations.sort();
  Ok(Report {
    violations,
    entry_count,
  })
}

/// Rejects symlinks anywhere under `<vault>/public`: a public interface must
/// not resolve links the validator cannot see through.
fn collect_public_symlinks(vault_root: &Path, violations: &mut Vec<String>) -> Result<(), ValidateError> {
  let public = vault_root.join("public");
  let Ok(metadata) = fs::symlink_metadata(&public) else {
    return Ok(()); // `find public -type l` never runs without the directory.
  };
  if metadata.file_type().is_symlink() {
    violations.push(format!(
      "{}: visibility: symlinks are not allowed in public/",
      public.display()
    ));
    return Ok(());
  }
  if !metadata.is_dir() {
    return Ok(());
  }
  let mut stack = vec![public];
  while let Some(dir) = stack.pop() {
    for entry in fs::read_dir(&dir)? {
      let entry = entry?;
      let path = entry.path();
      let file_type = entry.file_type()?;
      if file_type.is_symlink() {
        violations.push(format!(
          "{}: visibility: symlinks are not allowed in public/",
          path.display()
        ));
      } else if file_type.is_dir() {
        stack.push(path);
      }
    }
  }
  Ok(())
}

/// Collects the vault's Markdown entry files the way `find` did: the walk
/// prunes `.meta`, root-level backup directories, exactly
/// `public/_templates`, and skill-bundle directories, so only the entry
/// surface is validated. Dotfile Markdown stays in scope.
fn walk_markdown(vault_root: &Path) -> Result<Vec<PathBuf>, ValidateError> {
  let mut files = Vec::new();
  walk_dir(vault_root, vault_root, &mut files)?;
  // Deliberately unsorted: `find`'s readdir order decides which duplicate id
  // counts as the first definition, so keep the same traversal.
  Ok(files)
}

fn walk_dir(dir: &Path, root: &Path, files: &mut Vec<PathBuf>) -> Result<(), ValidateError> {
  if dir != root && pruned_dir(dir, root) {
    return Ok(());
  }
  for entry in fs::read_dir(dir)? {
    let entry = entry?;
    let path = entry.path();
    let file_type = entry.file_type()?;
    if file_type.is_symlink() {
      continue; // `find -type f` skips links; link targets are not entries.
    }
    if file_type.is_dir() {
      walk_dir(&path, root, files)?;
    } else if entry.file_name().to_string_lossy().ends_with(".md") {
      files.push(path);
    }
  }
  Ok(())
}

fn pruned_dir(dir: &Path, root: &Path) -> bool {
  let name = dir.file_name().unwrap_or_default().to_string_lossy().into_owned();
  let at_root = dir.parent() == Some(root);
  let (backup_main, backup_legacy) = backup_dir_names();
  let numbered = |base: &str| {
    name
      .strip_prefix(&format!("{base}-"))
      .is_some_and(|suffix| !suffix.is_empty() && suffix.chars().all(|c| c.is_ascii_digit()))
  };
  if at_root && (name == backup_main || name == backup_legacy || numbered(backup_main) || numbered(backup_legacy)) {
    return true;
  }
  if dir == root.join(".meta") {
    return true;
  }
  if dir == root.join("public").join("_templates") {
    return true;
  }
  let path = dir.to_string_lossy();
  for area in ["public", "internal", "private"] {
    if path.starts_with(&format!("{}/{}/skills/", root.to_string_lossy(), area)) {
      return true;
    }
  }
  false
}

const fn backup_dir_names() -> (&'static str, &'static str) {
  (configuration::BACKUP_DIR_NAME, configuration::LEGACY_BACKUP_DIR_NAME)
}

/// Validates one entry file against the frontmatter contract. Returns the
/// recorded `id` and TSV line when the id is present and well-formed — the
/// only ids the cross-file checks may reference.
fn check_entry(path: &Path, source: &str, violations: &mut Vec<String>) -> Option<(String, String)> {
  let display = path.display().to_string();
  let mut state = Frontmatter::default();
  let mut number = 0usize;
  for raw in source.lines() {
    number += 1;
    let line = raw.strip_suffix('\r').unwrap_or(raw);

    if contains_secret(line) {
      violations.push(format!("{display}: secrets: possible private key or provider token"));
    }

    if number == 1 && line != "---" {
      violations.push(format!(
        "{display}: frontmatter: file must begin with --- on the first line"
      ));
      return None;
    }
    if number == 1 {
      continue;
    }
    if state.closed {
      continue;
    }
    if line == "---" {
      state.closed = true;
      continue;
    }
    if blank_re().is_match(line) {
      continue;
    }
    if key_re().is_match(line) {
      let colon = line.find(':').expect("key_re matched: line has a colon");
      let key = &line[..colon];
      let value = line[colon + 1..].trim_start();
      if !key_shape_re().is_match(key) {
        violations.push(format!("{display}: frontmatter: invalid key/value line: {line}"));
        continue;
      }
      state.on_key(key, value);
    } else if indented_re().is_match(line) {
      state.on_block_line(line, &display, violations);
    } else {
      violations.push(format!(
        "{display}: frontmatter: invalid YAML-like key/value line: {line}"
      ));
    }
  }

  if !state.closed {
    violations.push(format!("{display}: frontmatter: missing closing --- delimiter"));
    return None;
  }
  state.finish(&display, violations)
}

/// The frontmatter parse state for one entry: the per-file equivalent of the
/// awk script's globals, consumed by [`Frontmatter::finish`] once the closing
/// delimiter has been seen.
#[allow(clippy::struct_excessive_bools)]
#[derive(Default)]
struct Frontmatter {
  fields: HashMap<String, String>,
  raw: HashMap<String, String>,
  block_key: String,
  closed: bool,
  scope_valid: bool,
  scope_bad: bool,
  scope_waiting: bool,
  scope_list: bool,
  scope_name: String,
  scope_names: HashMap<String, usize>,
  enforced_valid: bool,
  enforced_bad: bool,
  list_valid: HashMap<String, bool>,
  list_bad: HashMap<String, bool>,
  list_block: HashMap<String, bool>,
  tags_valid: bool,
  tags_block: bool,
  tag_items: usize,
}

impl Frontmatter {
  fn on_key(&mut self, key: &str, value: &str) {
    self.fields.insert(key.to_string(), scalar(value));
    self.raw.insert(key.to_string(), value.trim().to_string());
    self.block_key = key.to_string();

    if key == "scope" {
      self.scope_list = false;
      self.scope_valid = if value.trim().is_empty() {
        false
      } else {
        inline_scope(value, &mut self.scope_names)
      };
    }
    if key == "enforced_by" {
      self.enforced_valid = if value.trim().is_empty() {
        false
      } else {
        string_list(value)
      };
    }
    if matches!(key, "tools" | "agents" | "secrets") {
      let valid = if value.trim().is_empty() {
        false
      } else {
        skill_string_list(value)
      };
      self.list_valid.insert(key.to_string(), valid);
      if value.trim().is_empty() {
        self.list_block.insert(key.to_string(), true);
      }
    }
    if key == "tags" {
      let raw = value.trim();
      if bracketed_re().is_match(raw) {
        self.tags_valid = true;
      } else if raw.is_empty() {
        self.tags_block = true;
        self.tag_items = 0;
      }
    } else {
      self.tags_block = false;
    }
  }

  fn on_block_line(&mut self, line: &str, display: &str, violations: &mut Vec<String>) {
    if self.block_key == "scope" {
      self.on_scope_line(line);
    } else if self.block_key == "enforced_by" {
      let inline_set = self.fields.get("enforced_by").is_some_and(|value| !value.is_empty());
      if inline_set || !enforced_item_re().is_match(line) {
        self.enforced_bad = true;
      } else {
        self.enforced_valid = true;
      }
    } else if matches!(self.block_key.as_str(), "tools" | "agents" | "secrets") {
      let key = self.block_key.clone();
      let blocked = self.list_block.get(&key).copied().unwrap_or(false);
      if !blocked || !list_item_re().is_match(line) {
        self.list_bad.insert(key, true);
      } else {
        let item = list_item_prefix_re().replace(line, "");
        if skill_string_item(&item) {
          self.list_valid.insert(key, true);
        } else {
          self.list_bad.insert(key, true);
        }
      }
    }

    if self.tags_block && tags_item_re().is_match(line) {
      self.tag_items += 1;
    } else if self.block_key != "scope"
      && self.block_key != "enforced_by"
      && !tags_item_re().is_match(line)
      && !block_key_re().is_match(line)
    {
      violations.push(format!("{display}: frontmatter: invalid YAML-like block line: {line}"));
    }
  }

  fn on_scope_line(&mut self, line: &str) {
    let inline_set = self.fields.get("scope").is_some_and(|value| !value.is_empty());
    if inline_set {
      self.scope_bad = true;
    } else if scope_inline_re().is_match(line) {
      if self.scope_waiting {
        self.scope_bad = true;
      }
      self.scope_list = false;
      let rest = line.strip_prefix("  ").unwrap_or(line);
      let (name, list) = rest.split_once(':').expect("scope_inline_re matched a colon");
      let name = name.trim();
      if self.scope_names.contains_key(name) {
        self.scope_bad = true;
      } else {
        self.scope_names.insert(name.to_string(), 1);
      }
      let list_ok = if name == "projects" {
        project_slug_list(list)
      } else {
        string_list(list)
      };
      if !list_ok {
        self.scope_bad = true;
      }
      self.scope_name = name.to_string();
      self.scope_valid = true;
    } else if scope_name_re().is_match(line) {
      if self.scope_waiting {
        self.scope_bad = true;
      }
      let rest = line.strip_prefix("  ").unwrap_or(line);
      let name = rest
        .split(':')
        .next()
        .expect("scope_name_re matched a colon")
        .trim()
        .to_string();
      if self.scope_names.contains_key(&name) {
        self.scope_bad = true;
      } else {
        self.scope_names.insert(name.clone(), 1);
      }
      self.scope_name = name;
      self.scope_waiting = true;
      self.scope_list = true;
      self.scope_valid = true;
    } else if scope_item_re().is_match(line) && self.scope_list {
      if self.scope_name == "projects" {
        let item = scope_item_prefix_re().replace(line, "").to_string();
        let item = scalar(&item);
        if !slug_re().is_match(&item) {
          self.scope_bad = true;
        }
      }
      self.scope_waiting = false;
    } else {
      self.scope_bad = true;
    }
  }

  #[expect(clippy::too_many_lines, clippy::cognitive_complexity)]
  fn finish(&self, display: &str, violations: &mut Vec<String>) -> Option<(String, String)> {
    let tags_valid = self.tags_valid || (self.tags_block && self.tag_items > 0);
    let mut violation = |field: &str, reason: &str| {
      violations.push(format!("{display}: {field}: {reason}"));
    };

    for key in REQUIRED_FIELDS {
      if !self.fields.contains_key(key) {
        violation(key, "required field is missing");
      }
    }

    let mut recorded = None;
    if let Some(id) = self.fields.get("id") {
      if !id_re().is_match(id) {
        violation(
          "id",
          "must match (fact|preference|decision|project|person|procedure|rule|skill)-[a-z0-9-]+",
        );
      } else if self.fields.get("type").is_some_and(|entry_type| entry_type == "skill") && !skill_id_re().is_match(id) {
        violation("id", "skill IDs must use a lowercase hyphen-separated slug");
      } else {
        let visibility = match self.fields.get("visibility") {
          Some(value) if !value.is_empty() => value.as_str(),
          _ => "private",
        };
        let companion = self.fields.get("companion").map_or("", String::as_str);
        let entry_type = self.fields.get("type").map_or("", String::as_str);
        recorded = Some((
          id.clone(),
          format!("{id}\t{entry_type}\t{visibility}\t{companion}\t{display}"),
        ));
      }
    }

    if let Some(entry_type) = self.fields.get("type")
      && !TYPES.contains(&entry_type.as_str())
    {
      violation(
        "type",
        "must be fact, preference, decision, project, person, procedure, rule, or skill",
      );
    }
    if let (Some(id), Some(entry_type)) = (self.fields.get("id"), self.fields.get("type"))
      && !id.starts_with(&format!("{entry_type}-"))
    {
      violation("id", "must start with the entry type followed by a hyphen");
    }

    if self.fields.get("type").is_some_and(|entry_type| entry_type == "rule") {
      if !self.has("summary")
        || self.fields["summary"].is_empty()
        || starts_block_re().is_match(&self.fields["summary"])
      {
        violation("summary", "rule requires a non-empty single-line summary");
      }
      if !self.has("version") || !version_re().is_match(&self.fields["version"]) {
        violation("version", "rule requires a positive integer version");
      }
      if !self.has("scope") || !self.scope_valid || self.scope_bad || self.scope_waiting {
        violation("scope", "rule requires a mapping of scope names to string lists");
      }
      if let Some(always) = self.fields.get("always")
        && always != "true"
        && always != "false"
      {
        violation("always", "must be true or false");
      }
      if self.has("enforced_by") && (!self.enforced_valid || self.enforced_bad) {
        violation("enforced_by", "must be a list of tool names");
      }
    }

    if self.fields.get("type").is_some_and(|entry_type| entry_type == "skill") {
      if self.has("title") && !summary_string(&self.raw["title"]) {
        violation("title", "must be a YAML string");
      }
      if !self.has("description")
        || self.fields["description"].is_empty()
        || starts_block_re().is_match(&self.fields["description"])
        || !summary_string(&self.raw["description"])
      {
        violation("description", "skill requires a non-empty single-line description");
      }
      for key in ["tools", "agents", "secrets"] {
        if !self.has(key)
          || !self.list_valid.get(key).copied().unwrap_or(false)
          || self.list_bad.get(key).copied().unwrap_or(false)
        {
          violation(key, "skill requires a string list");
        }
      }
      if !self.has("version") || !version_re().is_match(&self.fields["version"]) {
        violation("version", "skill requires a positive integer version");
      }
      if !self.has("status") || !matches!(self.fields["status"].as_str(), "draft" | "active" | "deprecated") {
        violation("status", "must be draft, active, or deprecated");
      }
      if let Some(companion) = self.fields.get("companion")
        && !skill_id_re().is_match(companion)
      {
        violation("companion", "must be the ID of a private skill");
      }
    } else if self.fields.contains_key("companion") {
      violation("companion", "is only valid for skill entries");
    }

    if let Some(visibility) = self.fields.get("visibility")
      && !VISIBILITIES.contains(&visibility.as_str())
    {
      violation("visibility", "must be private, internal, or public");
    }
    if let Some(lifecycle) = self.fields.get("lifecycle")
      && !LIFECYCLES.contains(&lifecycle.as_str())
    {
      violation("lifecycle", "must be draft, active, superseded, or expired");
    }
    for key in ["author", "source_tool"] {
      if let Some(value) = self.fields.get(key)
        && !TOOLS.contains(&value.as_str())
      {
        eprintln!("{display}: {key}: warning: unrecognized identifier {value}");
      }
    }
    if let Some(created) = self.fields.get("created")
      && !date_re().is_match(created)
    {
      violation("created", "must match YYYY-MM-DD");
    }
    if let Some(modified) = self.fields.get("modified")
      && !date_re().is_match(modified)
    {
      violation("modified", "must match YYYY-MM-DD");
    }
    if self.has("tags") && !tags_valid {
      violation("tags", "must be a bracketed list or non-empty block list");
    }

    recorded
  }

  fn has(&self, key: &str) -> bool {
    self.fields.contains_key(key)
  }
}

/// Companion targets must be private skills: a companion id resolves only if
/// the referenced entry exists as `type: skill` with `visibility: private`.
fn companion_visibility(entry_lines: &[String], violations: &mut Vec<String>) {
  let mut types: HashMap<&str, &str> = HashMap::new();
  let mut visibilities: HashMap<&str, &str> = HashMap::new();
  for line in entry_lines {
    let fields: Vec<&str> = line.split('\t').collect();
    if fields.len() >= 5 {
      types.insert(fields[0], fields[1]);
      visibilities.insert(fields[0], fields[2]);
    }
  }
  for line in entry_lines {
    let fields: Vec<&str> = line.split('\t').collect();
    let Some(companion) = fields.get(3).copied().filter(|value| !value.is_empty()) else {
      continue;
    };
    let path = fields.get(4).copied().unwrap_or("");
    if let (Some(entry_type), Some(visibility)) = (types.get(companion), visibilities.get(companion))
      && (*entry_type != "skill" || *visibility != "private")
    {
      violations.push(format!("{path}: companion: {companion} must identify a private skill"));
    }
  }
}

/// A duplicate id fails with the id, the later path, and the first definition.
fn duplicate_ids(ids: &[(String, String)], violations: &mut Vec<String>) {
  let mut first_path: HashMap<&str, &str> = HashMap::new();
  for (id, path) in ids {
    if let Some(first) = first_path.get(id.as_str()) {
      violations.push(format!("{path}: id: duplicate {id} also defined in {first}"));
    } else {
      first_path.insert(id, path);
    }
  }
}

/// Every line that looks like a private key or provider token fails the entry,
/// but the match itself is never echoed — the file may be the secret.
fn contains_secret(line: &str) -> bool {
  static SECRETS: OnceLock<Mutex<Vec<Regex>>> = OnceLock::new();
  SECRETS
    .get_or_init(|| {
      Mutex::new(
        [
          r"(BEGIN (RSA|EC|OPENSSH) PRIVATE KEY|PRIVATE KEY)",
          r"gh[pousr]_[A-Za-z0-9]{20,}",
          r"glpat-[A-Za-z0-9_-]{20,}",
        ]
        .iter()
        .map(|pattern| Regex::new(pattern).expect("secret pattern is valid"))
        .collect(),
      )
    })
    .lock()
    .expect("secret patterns are available")
    .iter()
    .any(|pattern| pattern.is_match(line))
}

/// Runs the bundle helper; returns its stdout violations, the records it
/// wrote, and whether it completed. A failure adds a violation but does not
/// abort — the shell continued after `if ! …; then …; fi`.
fn run_bundle_helper(
  vault_root: &Path,
  helpers_dir: &Path,
  records_path: &Path,
  violations: &mut Vec<String>,
) -> (String, bool) {
  let helper = helpers_dir.join("validate-skill-bundles.py");
  let completed = match Command::new("python3")
    .arg(&helper)
    .arg(vault_root)
    .arg(records_path)
    .output()
  {
    Ok(output) => {
      if !output.stdout.is_empty() {
        violations.extend(String::from_utf8_lossy(&output.stdout).lines().map(str::to_string));
      }
      if !output.stderr.is_empty() {
        eprint!("{}", String::from_utf8_lossy(&output.stderr));
      }
      output.status.success()
    }
    Err(_) => false,
  };
  let records = fs::read_to_string(records_path).unwrap_or_default();
  (records, completed)
}

/// Runs the companion-body helper: its stdout is violations, and a non-zero
/// exit aborts validation the way `set -e` did.
fn run_companion_helper(
  entries_path: &Path,
  helpers_dir: &Path,
  violations: &mut Vec<String>,
) -> Result<(), ValidateError> {
  let helper = helpers_dir.join("check-skill-companion-bodies.py");
  let output = Command::new("python3")
    .arg(&helper)
    .arg(entries_path)
    .output()
    .map_err(|_| ValidateError::CompanionHelper)?;
  if !output.stdout.is_empty() {
    violations.extend(String::from_utf8_lossy(&output.stdout).lines().map(str::to_string));
  }
  if !output.status.success() {
    return Err(ValidateError::CompanionHelper);
  }
  Ok(())
}

/// Per-process scratch files for the helper's records and the combined entry
/// TSV, removed when validation ends.
struct TempFiles {
  dir: PathBuf,
}

static TEMP_SEQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(0);

impl TempFiles {
  fn new() -> Result<Self, ValidateError> {
    let seq = TEMP_SEQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("validate-vault-{}-{seq}", std::process::id()));
    fs::create_dir(&dir)?;
    fs::write(dir.join("bundle-records"), "")?;
    Ok(Self { dir })
  }

  fn records(&self) -> PathBuf {
    self.dir.join("bundle-records")
  }

  fn write_entries(&self, lines: &[String]) -> Result<PathBuf, ValidateError> {
    let path = self.dir.join("entries");
    let mut body = String::new();
    for line in lines {
      body.push_str(line);
      body.push('\n');
    }
    fs::write(&path, body)?;
    Ok(path)
  }
}

impl Drop for TempFiles {
  fn drop(&mut self) {
    let _ = fs::remove_dir_all(&self.dir);
  }
}

// ---------------------------------------------------------------------------
// The YAML-ish scalar dialect (ported from the awk helpers).
// ---------------------------------------------------------------------------

fn scalar(value: &str) -> String {
  let value = value.trim();
  if value.len() >= 2
    && ((value.starts_with('\'') && value.ends_with('\'')) || (value.starts_with('"') && value.ends_with('"')))
  {
    return value[1..value.len() - 1].to_string();
  }
  value.to_string()
}

fn string_list(value: &str) -> bool {
  let value = value.trim();
  let Some(inner) = value.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) else {
    return false;
  };
  let inner = inner.trim();
  if inner.is_empty() {
    return true;
  }
  inner.split(',').all(|part| {
    let item = part.trim();
    plain_item_re().is_match(item) || quoted_double_re().is_match(item) || quoted_single_re().is_match(item)
  })
}

fn project_slug_list(value: &str) -> bool {
  let value = value.trim();
  let Some(inner) = value.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) else {
    return false;
  };
  let inner = inner.trim();
  if inner.is_empty() {
    return true;
  }
  inner.split(',').all(|part| slug_re().is_match(&scalar(part.trim())))
}

/// Parses `scope: {name: [items], ...}` — the inline mapping dialect.
fn inline_scope(value: &str, scope_names: &mut HashMap<String, usize>) -> bool {
  let value = value.trim();
  let Some(inner) = value.strip_prefix('{').and_then(|rest| rest.strip_suffix('}')) else {
    return false;
  };
  let mut inner = inner.trim().to_string();
  while !inner.is_empty() {
    let Some(matched) = inline_scope_re().find(&inner) else {
      return false;
    };
    let item = matched.as_str();
    let colon = item.find(':').expect("inline scope matched a colon");
    let name = item[..colon].trim().to_string();
    if scope_names.contains_key(&name) {
      return false;
    }
    scope_names.insert(name.clone(), 1);
    let list = &item[colon + 1..];
    let ok = if name == "projects" {
      project_slug_list(list)
    } else {
      string_list(list)
    };
    if !ok {
      return false;
    }
    inner = inner[matched.end()..].trim().to_string();
    if !inner.is_empty() {
      if !inner.starts_with(',') {
        return false;
      }
      inner = inner[1..].trim().to_string();
      if inner.is_empty() {
        return false;
      }
    }
  }
  true
}

/// The quote-aware comma parser for `tools: [...]`-style lists.
fn skill_string_list(value: &str) -> bool {
  let value = value.trim();
  let Some(inner) = value.strip_prefix('[').and_then(|rest| rest.strip_suffix(']')) else {
    return false;
  };
  let inner = inner.trim();
  if inner.is_empty() {
    return true;
  }
  let bytes = inner.as_bytes();
  let mut item = String::new();
  let mut quote = b'\0';
  let mut i = 0usize;
  while i < bytes.len() {
    let character = bytes[i];
    let next = bytes.get(i + 1).copied().unwrap_or(b'\0');
    if quote != b'\0' {
      item.push(character as char);
      if quote == b'"' && character == b'\\' {
        if let Some(&escaped) = bytes.get(i + 1) {
          item.push(escaped as char);
        }
        i += 2;
        continue;
      }
      if quote == b'\'' && character == b'\'' && next == b'\'' {
        item.push('\'');
        i += 2;
        continue;
      }
      if character == quote {
        quote = b'\0';
      }
    } else if character == b'\'' || character == b'"' {
      quote = character;
      item.push(character as char);
    } else if character == b',' {
      if !skill_string_item(&item) {
        return false;
      }
      item.clear();
    } else {
      item.push(character as char);
    }
    i += 1;
  }
  quote == b'\0' && skill_string_item(&item)
}

fn skill_string_item(item: &str) -> bool {
  let item = item.trim();
  if item.starts_with('\'') || item.starts_with('"') {
    return quoted_skill_item(item) && item.len() > 2;
  }
  if !plain_item_re().is_match(item) {
    return false;
  }
  let lower = item.to_lowercase();
  !looks_like_yaml_scalar(&lower)
}

/// Summaries accept any non-plain scalar: quoted strings pass, block scalars,
/// YAML null/bool words, and numbers are rejected.
fn summary_string(value: &str) -> bool {
  let value = value.trim();
  if value.starts_with('\'') || value.starts_with('"') {
    return quoted_skill_item(value);
  }
  if value.starts_with('[') || value.starts_with('{') {
    return false;
  }
  let lower = value.to_lowercase();
  !looks_like_yaml_scalar(&lower)
}

/// The YAML null/bool/number words that would make an unquoted value a
/// non-string — checked against the lowercased item, like the awk `tolower`.
fn looks_like_yaml_scalar(lower: &str) -> bool {
  static WORDS: OnceLock<Regex> = OnceLock::new();
  static INT: OnceLock<Regex> = OnceLock::new();
  static BIN: OnceLock<Regex> = OnceLock::new();
  static OCT: OnceLock<Regex> = OnceLock::new();
  static HEX: OnceLock<Regex> = OnceLock::new();
  static FLOAT: OnceLock<Regex> = OnceLock::new();
  static EXP: OnceLock<Regex> = OnceLock::new();
  static SPECIAL: OnceLock<Regex> = OnceLock::new();

  WORDS
    .get_or_init(|| Regex::new(r"^(null|true|false|yes|no|on|off|y|n|~)$").expect("valid"))
    .is_match(lower)
    || INT
      .get_or_init(|| Regex::new(r"^[-+]?[0-9][0-9_]*$").expect("valid"))
      .is_match(lower)
    || BIN
      .get_or_init(|| Regex::new(r"^[-+]?0[b][01_]+$").expect("valid"))
      .is_match(lower)
    || OCT
      .get_or_init(|| Regex::new(r"^[-+]?0[o][0-7_]+$").expect("valid"))
      .is_match(lower)
    || HEX
      .get_or_init(|| Regex::new(r"^[-+]?0[x][0-9a-f_]+$").expect("valid"))
      .is_match(lower)
    || FLOAT
      .get_or_init(|| Regex::new(r"^[-+]?([0-9][0-9_]*\.[0-9_]*|\.[0-9][0-9_]*)([eE][-+]?[0-9]+)?$").expect("valid"))
      .is_match(lower)
    || EXP
      .get_or_init(|| Regex::new(r"^[-+]?[0-9][0-9_]*[eE][-+]?[0-9]+$").expect("valid"))
      .is_match(lower)
    || SPECIAL
      .get_or_init(|| Regex::new(r"^[-+]?\.(inf|nan)$").expect("valid"))
      .is_match(lower)
}

/// Scans a quoted scalar for balanced quotes and valid escapes, byte-for-byte
/// against the awk implementation.
fn quoted_skill_item(item: &str) -> bool {
  let item = item.trim();
  let bytes = item.as_bytes();
  if bytes.len() < 2 {
    return false;
  }
  let quote = bytes[0];
  if (quote != b'\'' && quote != b'"') || bytes[bytes.len() - 1] != quote {
    return false;
  }
  let mut i = 1usize;
  while i < bytes.len() - 1 {
    let character = bytes[i];
    if quote == b'"' && character == b'\\' {
      if i + 1 >= bytes.len() - 1 {
        return false;
      }
      i += 1;
      let escaped = bytes[i];
      if ESCAPABLE.contains(&escaped) {
        i += 1;
        continue;
      }
      if matches!(escaped, b'x' | b'u' | b'U') {
        let digits = match escaped {
          b'x' => 2,
          b'u' => 4,
          _ => 8,
        };
        let start = i + 1;
        let end = start + digits;
        let Some(hex) = bytes.get(start..end) else {
          return false;
        };
        if hex.len() != digits || !hex.iter().all(u8::is_ascii_hexdigit) {
          return false;
        }
        i = end;
        continue;
      }
      return false;
    }
    if quote == b'\'' && character == b'\'' {
      if bytes.get(i + 1) == Some(&b'\'') && i + 1 < bytes.len() - 1 {
        i += 2;
        continue;
      }
      return false;
    }
    if quote == b'"' && character == b'"' {
      return false;
    }
    i += 1;
  }
  true
}

const ESCAPABLE: &[u8] = b"0abtnvfre \"/\\N_LP";

pub(crate) const REQUIRED_FIELDS: [&str; 9] = [
  "id",
  "type",
  "title",
  "created",
  "modified",
  "author",
  "source_tool",
  "lifecycle",
  "tags",
];

const TYPES: [&str; 8] = [
  "fact",
  "preference",
  "decision",
  "project",
  "person",
  "procedure",
  "rule",
  "skill",
];

const VISIBILITIES: [&str; 3] = ["private", "internal", "public"];

const LIFECYCLES: [&str; 4] = ["draft", "active", "superseded", "expired"];

const TOOLS: [&str; 6] = ["cursor", "claude-code", "codex", "hermes", "pi", "manual"];

/// Compiles a validator pattern once; all call sites share the statics below.
fn compile(pattern: &str) -> Regex {
  Regex::new(pattern).expect("validator pattern is valid")
}

fn id_re() -> &'static Regex {
  static RE: OnceLock<Regex> = OnceLock::new();
  RE.get_or_init(|| compile(r"^(fact|preference|decision|project|person|procedure|rule|skill)-[a-z0-9-]+$"))
}

fn skill_id_re() -> &'static Regex {
  static RE: OnceLock<Regex> = OnceLock::new();
  RE.get_or_init(|| compile(r"^skill-[a-z0-9]+(-[a-z0-9]+)*$"))
}

fn key_re() -> &'static Regex {
  static RE: OnceLock<Regex> = OnceLock::new();
  RE.get_or_init(|| compile(r"^[^\s][^:]*:\s*"))
}

fn key_shape_re() -> &'static Regex {
  static RE: OnceLock<Regex> = OnceLock::new();
  RE.get_or_init(|| compile(r"^[A-Za-z_][A-Za-z0-9_-]*$"))
}

fn blank_re() -> &'static Regex {
  static RE: OnceLock<Regex> = OnceLock::new();
  RE.get_or_init(|| compile(r"^\s*$"))
}

fn indented_re() -> &'static Regex {
  static RE: OnceLock<Regex> = OnceLock::new();
  RE.get_or_init(|| compile(r"^\s+"))
}

fn bracketed_re() -> &'static Regex {
  static RE: OnceLock<Regex> = OnceLock::new();
  RE.get_or_init(|| compile(r"^\[.*\]$"))
}

fn tags_item_re() -> &'static Regex {
  static RE: OnceLock<Regex> = OnceLock::new();
  RE.get_or_init(|| compile(r"^\s+-([ \t].*)?$"))
}

fn block_key_re() -> &'static Regex {
  static RE: OnceLock<Regex> = OnceLock::new();
  RE.get_or_init(|| compile(r"^\s+[A-Za-z_][A-Za-z0-9_-]*:\s.*"))
}

fn list_item_re() -> &'static Regex {
  static RE: OnceLock<Regex> = OnceLock::new();
  RE.get_or_init(|| compile(r"^  -[ \t]+[^ \t].*$"))
}

fn list_item_prefix_re() -> &'static Regex {
  static RE: OnceLock<Regex> = OnceLock::new();
  RE.get_or_init(|| compile(r"^  -[ \t]+"))
}

fn enforced_item_re() -> &'static Regex {
  static RE: OnceLock<Regex> = OnceLock::new();
  RE.get_or_init(|| compile(r"^  -[ \t]+[^ \t].*$"))
}

fn scope_inline_re() -> &'static Regex {
  static RE: OnceLock<Regex> = OnceLock::new();
  RE.get_or_init(|| compile(r"^  (languages|paths|tasks|projects):\s*\[[^\[\]]*\]\s*$"))
}

fn scope_name_re() -> &'static Regex {
  static RE: OnceLock<Regex> = OnceLock::new();
  RE.get_or_init(|| compile(r"^  (languages|paths|tasks|projects):\s*$"))
}

fn scope_item_re() -> &'static Regex {
  static RE: OnceLock<Regex> = OnceLock::new();
  RE.get_or_init(|| compile(r"^    -[ \t]+[^ \t].*$"))
}

fn scope_item_prefix_re() -> &'static Regex {
  static RE: OnceLock<Regex> = OnceLock::new();
  RE.get_or_init(|| compile(r"^    -[ \t]+"))
}

fn starts_block_re() -> &'static Regex {
  static RE: OnceLock<Regex> = OnceLock::new();
  RE.get_or_init(|| compile(r"^[>|]"))
}

fn date_re() -> &'static Regex {
  static RE: OnceLock<Regex> = OnceLock::new();
  RE.get_or_init(|| compile(r"^[0-9]{4}-[0-9]{2}-[0-9]{2}$"))
}

fn version_re() -> &'static Regex {
  static RE: OnceLock<Regex> = OnceLock::new();
  RE.get_or_init(|| compile(r"^[1-9][0-9]*$"))
}

fn slug_re() -> &'static Regex {
  static RE: OnceLock<Regex> = OnceLock::new();
  RE.get_or_init(|| compile(r"^[a-z0-9]+(-[a-z0-9]+)*$"))
}

fn plain_item_re() -> &'static Regex {
  static RE: OnceLock<Regex> = OnceLock::new();
  RE.get_or_init(|| compile(r"^[A-Za-z0-9_.*?/!+@-]+$"))
}

fn quoted_double_re() -> &'static Regex {
  static RE: OnceLock<Regex> = OnceLock::new();
  RE.get_or_init(|| compile(r#"^"[^"\[\]{},]+"$"#))
}

fn quoted_single_re() -> &'static Regex {
  static RE: OnceLock<Regex> = OnceLock::new();
  RE.get_or_init(|| compile(r"^'[^'\[\]{},]+'$"))
}

fn inline_scope_re() -> &'static Regex {
  static RE: OnceLock<Regex> = OnceLock::new();
  RE.get_or_init(|| compile(r"^(languages|paths|tasks|projects)\s*:\s*\[[^\[\]]*\]"))
}
