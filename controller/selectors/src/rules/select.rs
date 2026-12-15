//! Validate rule metadata before matching explicit selection dimensions.

use {
  super::{
    fields::{
      frontmatter,
      rule_error,
      valid_id,
      valid_slug,
    },
    files::{
      project_map,
      read_bounded,
      rule_paths,
    },
  },
  crate::__internal::prelude::*,
};

sot_macros::export_module!(rules::select);

const MAX_SUMMARY_BYTES: usize = 512;
const MAX_PATH_BYTES: usize = 1_024;
const MAX_FRONTMATTER_BYTES: usize = 65_536;
const MAX_SOURCE_BYTES: usize = 2_000_000;
const MAX_CATALOG_BYTES: usize = 3_000_000;
const MAX_CATALOG_ENTRIES: usize = 512;

fn secret_like(summary: &str) -> bool {
  static PATTERNS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(
      r"-----BEGIN (?:RSA |EC |OPENSSH )?PRIVATE KEY-----|gh[pousr]_[A-Za-z0-9_]{20,}|glpat-[A-Za-z0-9_-]{20,}",
    )
    .expect("valid secret patterns")
  });
  PATTERNS.is_match(summary)
}

/// Maximum work units for one complete rule selection.
pub const MATCH_BUDGET: usize = 2_000_000;

/// Explicit context used to match a rule scope.
pub struct Context<'a> {
  /// Project slug, supplied by the caller.
  pub project: &'a str,
  /// Language of the current task, when known.
  pub language: Option<&'a str>,
  /// Project-relative source path, when known.
  pub path: Option<&'a str>,
  /// Task type, when known.
  pub task: Option<&'a str>,
}

impl Copy for Context<'_> {}

#[allow(clippy::expl_impl_clone_on_copy)]
impl Clone for Context<'_> {
  fn clone(&self) -> Self {
    *self
  }
}

/// Match a validated scope and its optional legacy project mapping.
///
/// The shared budget is reduced for each glob comparison. Missing context never
/// matches a constrained dimension. An exhausted budget fails the selection.
///
/// # Errors
///
/// Returns an error if matching exhausts the supplied work budget.
pub fn matches_scope(
  scope: &Scope,
  mapped_project: Option<&str>,
  context: Context<'_>,
  budget: &mut usize,
) -> Result<bool> {
  if mapped_project.is_some_and(|mapped| mapped != context.project)
    || scope
      .get("projects")
      .is_some_and(|projects| !projects.iter().any(|project| project == context.project))
  {
    return Ok(false);
  }
  for (key, actual) in [
    ("languages", context.language),
    ("paths", context.path),
    ("tasks", context.task),
  ] {
    let Some(patterns) = scope.get(key) else { continue };
    let Some(actual) = actual else { return Ok(false) };
    let mut found = false;
    for pattern in patterns {
      if glob_matches(actual, pattern, budget)? {
        found = true;
        break;
      }
    }
    if !found {
      return Ok(false);
    }
  }
  Ok(true)
}

fn glob_matches(actual: &str, pattern: &str, budget: &mut usize) -> Result<bool> {
  let text: Vec<char> = actual.chars().collect();
  let pattern: Vec<char> = pattern.chars().collect();
  if pattern.len() > MAX_PATH_BYTES {
    return Err(Error::PatternTooLong);
  }
  let cost = (text.len() + 1).saturating_mul(pattern.len() + 1);
  *budget = budget.checked_sub(cost).ok_or(Error::MatchingBudgetExceeded)?;
  let mut rows = vec![vec![false; text.len() + 1]; pattern.len() + 1];
  rows[pattern.len()][text.len()] = true;
  for i in (0..pattern.len()).rev() {
    let mut slash_match = false;
    for j in (0..=text.len()).rev() {
      rows[i][j] = if pattern[i] == '*' {
        if pattern.get(i + 1) == Some(&'*') {
          if pattern.get(i + 2) == Some(&'/') {
            if j < text.len() && text[j] == '/' && rows[i + 3][j + 1] {
              slash_match = true;
            }
            rows[i + 3][j] || slash_match
          } else {
            rows[i + 2][j] || (j < text.len() && rows[i][j + 1])
          }
        } else {
          rows[i + 1][j] || (j < text.len() && text[j] != '/' && rows[i][j + 1])
        }
      } else if pattern[i] == '?' {
        j < text.len() && text[j] != '/' && rows[i + 1][j + 1]
      } else {
        j < text.len() && text[j] == pattern[i] && rows[i + 1][j + 1]
      };
    }
  }
  Ok(rows[0][0])
}

fn validate(raw: &[u8], path: &Path, mapping: &BTreeMap<String, String>) -> Result<(Fields, Scope)> {
  let fields = frontmatter(raw, path)?;
  if !fields.active() {
    return Ok((fields, Scope::new()));
  }
  let scope = fields.scope(path)?;
  let id = fields.get("id");
  if !valid_id(id) || id.len() > 256 {
    return Err(rule_error(path, "active rule has an invalid or oversized ID"));
  }
  let summary = fields.get("summary");
  if summary.is_empty() || summary.chars().any(|c| c < '\u{20}') || summary.len() > MAX_SUMMARY_BYTES {
    return Err(rule_error(
      path,
      "active rule has a missing, invalid, or oversized summary",
    ));
  }
  if secret_like(summary) {
    return Err(rule_error(
      path,
      "active rule summary contains a disallowed secret-like value",
    ));
  }
  if let (Some(projects), Some(mapped)) = (scope.get("projects"), mapping.get(id))
    && !projects.contains(mapped)
  {
    return Err(rule_error(path, "project map conflicts with scope.projects"));
  }
  Ok((fields, scope))
}

fn entry_path(vault: &Path, path: &Path) -> Result<String> {
  let relative = path.strip_prefix(vault).map_err(|source| Error::Outside {
    path: path.to_owned(),
    source,
  })?;
  let mut parts = Vec::new();
  for part in relative.components() {
    let Component::Normal(part) = part else {
      return Err(rule_error(path, "rule path is not relative"));
    };
    parts.push(
      part
        .to_str()
        .ok_or_else(|| rule_error(path, "rule path is not UTF-8"))?,
    );
  }
  let entry = parts.join("/");
  if entry.len() > MAX_PATH_BYTES {
    return Err(rule_error(path, "rule path exceeds the 1024-byte limit"));
  }
  Ok(entry)
}

/// Inputs for rule matching or public catalog capture.
pub struct Request<'a> {
  /// Root of the selected vault.
  pub vault: &'a Path,
  /// JSON file mapping rule IDs to project slugs.
  pub map: &'a Path,
  /// Explicit project slug; required outside catalog mode.
  pub project: Option<&'a str>,
  /// Optional language filter.
  pub language: Option<&'a str>,
  /// Optional project-relative POSIX source path.
  pub source_path: Option<&'a str>,
  /// Optional task filter.
  pub task: Option<&'a str>,
  /// Maximum number of results, from 1 through 51.
  pub limit: usize,
  /// Return the public source catalog rather than matching a context.
  pub catalog: bool,
}

/// Selects active rules matching the requested project and context.
///
/// The vault scan is bounded, rejects symlinked rule trees, and returns paths
/// relative to the vault. Catalog mode preserves exact source bytes as Base64.
///
/// # Errors
///
/// Returns an error for an invalid context, unsafe or unreadable vault entry,
/// malformed active rule, invalid project map, or exceeded work limit.
pub fn run(request: &Request<'_>) -> Result<Value> {
  let Request {
    vault,
    map,
    project,
    language,
    source_path,
    task,
    limit,
    catalog,
  } = request;
  if !catalog && !project.is_some_and(valid_slug) {
    return Err(Error::Context("--project must be a lowercase hyphen-separated slug"));
  }
  if source_path.is_some_and(|path| {
    Path::new(path).is_absolute()
      || path.contains('\\')
      || Path::new(path).components().any(|part| part == Component::ParentDir)
  }) {
    return Err(Error::Context(
      "--path must be a project-relative POSIX path without '..'",
    ));
  }
  if !(1..=51).contains(limit) {
    return Err(Error::Context("--limit must be between 1 and 51"));
  }
  let mapping = project_map(map)?;
  let paths = rule_paths(vault, *catalog)?;
  let mut records = Vec::new();
  let mut source_bytes = 0;
  let mut budget = MATCH_BUDGET;
  for path in paths {
    if *catalog {
      let raw = read_bounded(&path, MAX_SOURCE_BYTES + 1)?;
      if raw.len() > MAX_SOURCE_BYTES {
        return Err(rule_error(&path, "public rule exceeds the source byte limit"));
      }
      source_bytes += raw.len();
      if source_bytes > MAX_CATALOG_BYTES {
        return Err(rule_error(
          &path,
          "public rule catalog exceeds its aggregate source byte limit",
        ));
      }
      let (fields, scope) = validate(&raw, &path, &mapping)?;
      let mut record = json!({
        "path": entry_path(vault, &path)?,
        "source": STANDARD.encode(&raw),
        "active": fields.active(),
      });
      if fields.active() {
        record["id"] = json!(fields.get("id"));
        record["summary"] = json!(fields.get("summary"));
        record["scope"] = json!(scope);
        record["mapped_project"] = json!(mapping.get(fields.get("id")));
      }
      records.push(record);
      if records.len() > MAX_CATALOG_ENTRIES {
        return Err(rule_error(
          &path,
          "public rule catalog exceeds its 512-entry verification limit",
        ));
      }
    } else {
      let raw = read_bounded(&path, MAX_FRONTMATTER_BYTES)?;
      let (fields, scope) = validate(&raw, &path, &mapping)?;
      if fields.active()
        && matches_scope(
          &scope,
          mapping.get(fields.get("id")).map(String::as_str),
          Context {
            project: project.unwrap_or_default(),
            language: *language,
            path: *source_path,
            task: *task,
          },
          &mut budget,
        )?
      {
        records
          .push(json!({ "id": fields.get("id"), "path": entry_path(vault, &path)?, "summary": fields.get("summary") }));
        if records.len() > *limit {
          records.truncate(*limit);
          break;
        }
      }
    }
  }
  Ok(Value::Array(records))
}
