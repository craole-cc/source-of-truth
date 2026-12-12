//! Runs bounded, scope-aware rule selection against the active pristine snapshot.

use crate::{
  __internal::prelude::*,
  vault::MAX_PATH_BYTES,
};

const MAX_RULE_RESULTS: usize = 50;
const MAX_SELECTOR_OUTPUT_BYTES: usize = 128_000;
const SELECTOR_TIMEOUT_POLLS: usize = 200;

type CatalogSelection = (Value, Vec<(String, Vec<u8>)>);

#[derive(Debug, ThisError)]
pub(super) enum RuleSelectionError {
  #[error("{0}")]
  Message(String),
  #[error("rule selector is unavailable")]
  SelectorSpawn(#[source] IOError),
  #[error("could not read rule selector output")]
  SelectorRead(#[source] IOError),
  #[error("rule selection could not collect its result")]
  SelectorWait(#[source] IOError),
  #[error("rule selection output reader failed")]
  OutputReaderPanicked,
  #[error("invalid rule source encoding")]
  InvalidSourceEncoding(#[source] Base64DecodeError),
  #[error("could not encode rule summaries")]
  EncodeSummaries(#[source] JsonError),
  #[error("rule selection returned an invalid result")]
  InvalidResult(#[source] JsonError),
}

impl From<String> for RuleSelectionError {
  fn from(message: String) -> Self {
    Self::Message(message)
  }
}

impl From<&str> for RuleSelectionError {
  fn from(message: &str) -> Self {
    Self::Message(message.to_owned())
  }
}

pub(super) fn select_summaries(
  vault_root: &Path,
  selector: &Path,
  project_map: &Path,
  arguments: &Value,
  snapshot_commit: &str,
) -> StdResult<Value, RuleSelectionError> {
  let project = required_string(arguments, "project", 128)?;
  if !is_project_slug(project) {
    return Err("project must be a lowercase hyphen-separated slug".into());
  }
  let language = optional_string(arguments, "language", 64)?;
  let source_path = optional_string(arguments, "path", MAX_PATH_BYTES)?;
  let task = optional_string(arguments, "task", 128)?;
  if source_path.is_some_and(|path| !is_safe_relative_path(path)) {
    return Err("path must be a project-relative POSIX path".into());
  }

  let mut command = Command::new("python3");
  command
    .arg("-I")
    .arg("-B")
    .arg(selector.as_os_str())
    .arg("--vault-root")
    .arg(vault_root.as_os_str())
    .arg(format!("--project={project}"))
    .arg(format!("--limit={}", MAX_RULE_RESULTS + 1))
    .arg("--project-map")
    .arg(project_map.as_os_str());
  if let Some(language) = language {
    command.arg(format!("--language={language}"));
  }
  if let Some(source_path) = source_path {
    command.arg(format!("--path={source_path}"));
  }
  if let Some(task) = task {
    command.arg(format!("--task={task}"));
  }
  command.stdout(Stdio::piped()).stderr(Stdio::null());

  let mut child = command.spawn().map_err(RuleSelectionError::SelectorSpawn)?;
  let mut stdout = child
    .stdout
    .take()
    .ok_or_else(|| "rule selector output is unavailable".to_owned())?;
  let stdout_reader = thread::spawn(move || {
    let mut captured = Vec::with_capacity(MAX_SELECTOR_OUTPUT_BYTES + 1);
    let mut buffer = [0_u8; 8_192];
    loop {
      let count = stdout.read(&mut buffer).map_err(RuleSelectionError::SelectorRead)?;
      if count == 0 {
        break;
      }
      let remaining = (MAX_SELECTOR_OUTPUT_BYTES + 1).saturating_sub(captured.len());
      captured.extend_from_slice(&buffer[..count.min(remaining)]);
    }
    Ok::<_, RuleSelectionError>(captured)
  });
  let mut exited = false;
  for _ in 0..SELECTOR_TIMEOUT_POLLS {
    match child.try_wait() {
      Ok(Some(_)) => {
        exited = true;
        break;
      }
      Ok(None) => thread::sleep(Duration::from_millis(25)),
      Err(_) => break,
    }
  }
  if !exited {
    let _ = child.kill();
    let _ = child.wait();
    let _ = stdout_reader.join();
    return Err("rule selection exceeded its time limit".into());
  }

  let output = child.wait_with_output().map_err(RuleSelectionError::SelectorWait)?;
  let selector_stdout = stdout_reader
    .join()
    // The panic payload is not an Error and may include private selector details.
    .map_err(|_panic_payload| RuleSelectionError::OutputReaderPanicked)??;
  if !output.status.success() || selector_stdout.len() > MAX_SELECTOR_OUTPUT_BYTES {
    return Err("rule selection failed; check the active vault's rule metadata".into());
  }
  format_summaries(&selector_stdout, snapshot_commit)
}

/// Selects from the immutable metadata captured by the isolated preparation helper.
pub(super) fn select_catalog(
  catalog: &[Value],
  arguments: &Value,
  commit: &str,
) -> StdResult<CatalogSelection, RuleSelectionError> {
  let object = arguments
    .as_object()
    .ok_or_else(|| "rule selection arguments must be an object".to_owned())?;
  if object
    .keys()
    .any(|key| !matches!(key.as_str(), "project" | "language" | "path" | "task"))
  {
    return Err("rule selection has unsupported arguments".into());
  }
  let project = required_string(arguments, "project", 128)?;
  if !is_project_slug(project) {
    return Err("project must be a lowercase hyphen-separated slug".into());
  }
  let language = optional_string(arguments, "language", 64)?;
  let path = optional_string(arguments, "path", MAX_PATH_BYTES)?;
  let task = optional_string(arguments, "task", 128)?;
  if path.is_some_and(|value| !is_safe_relative_path(value)) {
    return Err("path must be a project-relative POSIX path".into());
  }
  let mut rules = Vec::new();
  let mut sources = Vec::new();
  let mut budget = 2_000_000_usize;
  for entry in catalog {
    let source_path = entry.get("path").and_then(Value::as_str).ok_or("invalid rule path")?;
    if !source_path.starts_with("public/rules/") || !is_safe_relative_path(source_path) {
      return Err("invalid public rule path".into());
    }
    let source = entry
      .get("source")
      .and_then(Value::as_str)
      .ok_or("missing rule source")?;
    let source = BASE64_STANDARD
      .decode(source)
      .map_err(RuleSelectionError::InvalidSourceEncoding)?;
    sources.push((source_path.trim_start_matches("public/").to_owned(), source));
    let active = entry
      .get("active")
      .and_then(Value::as_bool)
      .ok_or("invalid rule status")?;
    if !active {
      continue;
    }
    let scope = entry
      .get("scope")
      .and_then(Value::as_object)
      .ok_or("invalid rule catalog scope")?;
    if let Some(mapped) = entry.get("mapped_project").filter(|value| !value.is_null())
      && mapped.as_str().ok_or("invalid mapped project")? != project
    {
      continue;
    }
    if let Some(projects) = scope.get("projects") {
      let projects = projects.as_array().ok_or("invalid rule catalog projects")?;
      if !projects.iter().any(|value| value.as_str() == Some(project)) {
        continue;
      }
    }
    let mut matches = true;
    for (key, actual) in [("languages", language), ("paths", path), ("tasks", task)] {
      if let Some(patterns) = scope.get(key) {
        let patterns = patterns.as_array().ok_or("invalid rule catalog patterns")?;
        let Some(actual) = actual else {
          matches = false;
          break;
        };
        let mut pattern_found = false;
        for pattern in patterns {
          if glob_matches(actual, pattern.as_str().ok_or("invalid rule pattern")?, &mut budget)? {
            pattern_found = true;
            break;
          }
        }
        if !pattern_found {
          matches = false;
          break;
        }
      }
    }
    if matches {
      let id = entry.get("id").and_then(Value::as_str).ok_or("invalid rule ID")?;
      let path = entry.get("path").and_then(Value::as_str).ok_or("invalid rule path")?;
      let summary = entry
        .get("summary")
        .and_then(Value::as_str)
        .ok_or("invalid rule summary")?;
      if !path.starts_with("public/rules/") || !is_safe_relative_path(path) {
        return Err("invalid public rule path".into());
      }
      rules.push(json!({"id":id,"path":path,"summary":summary}));
      if rules.len() > MAX_RULE_RESULTS {
        return Err("more than 50 rules match; narrow the project, language, path, or task scope".into());
      }
    }
  }
  let bytes = serde_json::to_vec(&rules).map_err(RuleSelectionError::EncodeSummaries)?;
  Ok((format_summaries(&bytes, commit)?, sources))
}

fn glob_matches(value: &str, pattern: &str, budget: &mut usize) -> StdResult<bool, String> {
  let text = value.chars().collect::<Vec<_>>();
  let pattern = pattern.chars().collect::<Vec<_>>();
  if pattern.len() > MAX_PATH_BYTES {
    return Err("rule scope pattern exceeds its length limit".into());
  }
  let cost = (text.len() + 1).saturating_mul(pattern.len() + 1);
  *budget = budget
    .checked_sub(cost)
    .ok_or("rule selection exceeds its matching budget")?;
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

fn format_summaries(selector_stdout: &[u8], snapshot_commit: &str) -> StdResult<Value, RuleSelectionError> {
  let rules: Vec<Value> = serde_json::from_slice(selector_stdout).map_err(RuleSelectionError::InvalidResult)?;
  if rules.len() > MAX_RULE_RESULTS {
    return Err("more than 50 rules match; narrow the project, language, path, or task scope".into());
  }
  let count = rules.len();
  let summary_text = rules
    .iter()
    .map(|rule| {
      let id = rule.get("id").and_then(Value::as_str).filter(|value| !value.is_empty());
      let summary = rule
        .get("summary")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty());
      let path = rule
        .get("path")
        .and_then(Value::as_str)
        .filter(|value| !value.is_empty());
      match (id, summary, path) {
        (Some(id), Some(summary), Some(path)) => Ok(format!("{id}: {summary} ({path})")),
        _ => Err("rule selector returned a summary without required fields".to_owned()),
      }
    })
    .collect::<StdResult<Vec<_>, _>>()?
    .join("\n");
  let summary_text = format!(
    "{count} matching rule summaries\nsnapshot_commit: {snapshot_commit}\nRead a selected path with bm_read exact_source=true and expected_snapshot_commit set to this value.\n{summary_text}"
  );

  Ok(json!({
    "content":[{"type":"text","text":summary_text}],
    "structuredContent":{
      "rules":rules,
      "snapshot_commit":snapshot_commit
    }
  }))
}

fn required_string<'a>(arguments: &'a Value, name: &str, limit: usize) -> StdResult<&'a str, String> {
  let value = arguments
    .get(name)
    .and_then(Value::as_str)
    .ok_or_else(|| format!("{name} must be a string"))?;
  if value.is_empty() || value.len() > limit || value.contains('\0') {
    return Err(format!("{name} is invalid"));
  }
  Ok(value)
}

fn optional_string<'a>(arguments: &'a Value, name: &str, limit: usize) -> StdResult<Option<&'a str>, String> {
  let Some(value) = arguments.get(name) else {
    return Ok(None);
  };
  let value = value.as_str().ok_or_else(|| format!("{name} must be a string"))?;
  if value.is_empty() || value.len() > limit || value.contains('\0') {
    return Err(format!("{name} is invalid"));
  }
  Ok(Some(value))
}

fn is_project_slug(value: &str) -> bool {
  let mut previous_hyphen = true;
  for character in value.chars() {
    if character == '-' {
      if previous_hyphen {
        return false;
      }
      previous_hyphen = true;
    } else if character.is_ascii_lowercase() || character.is_ascii_digit() {
      previous_hyphen = false;
    } else {
      return false;
    }
  }
  !previous_hyphen
}

fn is_safe_relative_path(value: &str) -> bool {
  !value.starts_with('/')
    && !value.contains('\\')
    && value
      .split('/')
      .all(|component| !component.is_empty() && component != "." && component != "..")
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn snapshot_pin_is_visible_in_text_for_owner_and_public_selection() {
    let summaries = vec![json!({"id":"rule-example", "summary":"Example rule", "path":"public/rules/example.md"})];
    let encoded = serde_json::to_vec(&summaries).expect("encode fixture");
    let owner = format_summaries(&encoded, "owner-commit").expect("owner selection");
    let catalog = vec![
      json!({"id":"rule-example", "summary":"Example rule", "path":"public/rules/example.md",
      "source":"", "active":true, "scope":{}, "mapped_project":null}),
    ];
    let (public, _) =
      select_catalog(&catalog, &json!({"project":"example"}), "public-commit").expect("public selection");
    for (response, commit) in [(owner, "owner-commit"), (public, "public-commit")] {
      let text = response
        .pointer("/content/0/text")
        .and_then(Value::as_str)
        .expect("text content");
      assert!(text.contains(&format!("snapshot_commit: {commit}")));
      assert!(text.contains("expected_snapshot_commit"));
      assert_eq!(response["structuredContent"]["snapshot_commit"], commit);
    }
  }

  #[test]
  fn catalog_scope_matches_python_selector_patterns() {
    for (path, pattern, expected) in [
      ("src/main.rs", "src/**/*.rs", true),
      ("src/nested/main.rs", "src/**/*.rs", true),
      ("src/nested/main.rs", "src/*.rs", false),
      ("src/abc.rs", "src/???.rs", true),
      ("src/a/b.rs", "src/???.rs", false),
      ("ab", "**/b", false),
      ("a/b", "**/b", true),
      ("b", "**/b", true),
      ("rust", "r*", true),
    ] {
      assert_eq!(
        glob_matches(path, pattern, &mut 2_000_000).expect("match scope"),
        expected,
        "{path} {pattern}"
      );
    }
    let catalog = vec![
      json!({"id":"rule-one","path":"public/rules/one.md","summary":"One", "source":"", "active":true,
        "scope":{"projects":["source-of-truth"],"languages":["rust"],"paths":["src/**/*.rs"]},"mapped_project":null}),
      json!({"id":"rule-one","path":"public/rules/two.md","summary":"Two", "source":"", "active":true,
        "scope":{"languages":["rust"]},"mapped_project":"other"}),
      json!({"path":"public/rules/inactive.md","source":"", "active":false}),
    ];
    let (selected, sources) = select_catalog(
      &catalog,
      &json!({"project":"source-of-truth","language":"rust","path":"src/main.rs"}),
      "abc",
    )
    .expect("select");
    assert_eq!(
      selected["structuredContent"]["rules"].as_array().expect("rules").len(),
      1
    );
    assert_eq!(sources.len(), 3);
    let (missing, _) = select_catalog(&catalog, &json!({"project":"source-of-truth"}), "abc").expect("select");
    assert_eq!(
      missing["structuredContent"]["rules"]
        .as_array()
        .expect("rules")
        .as_slice(),
      &[] as &[Value]
    );
    assert!(
      select_catalog(
        &catalog,
        &json!({"project":"source-of-truth","visibility":"private"}),
        "abc"
      )
      .is_err()
    );
  }

  #[test]
  fn catalog_rejects_partial_results_but_preserves_duplicate_ids() {
    let entry = |index| json!({"id":"rule-same","path":format!("public/rules/{index}.md"),"summary":"same", "source":"", "active":true,"scope":{},"mapped_project":null});
    let catalog = (0..=MAX_RULE_RESULTS).map(entry).collect::<Vec<_>>();
    assert!(select_catalog(&catalog, &json!({"project":"example"}), "abc").is_err());
    let (selected, _) = select_catalog(&catalog[..2], &json!({"project":"example"}), "abc").expect("select duplicates");
    assert_eq!(
      selected["structuredContent"]["rules"].as_array().expect("rules").len(),
      2
    );
  }

  #[test]
  fn project_identity_must_be_an_explicit_slug() {
    for invalid in ["", "../source-of-truth", "SourceOfTruth", "source--of-truth"] {
      assert!(!is_project_slug(invalid));
    }
    assert!(is_project_slug("source-of-truth"));
  }

  #[test]
  fn source_path_must_be_project_relative() {
    assert!(is_safe_relative_path("macros/procedural/src/lib.rs"));
    assert!(!is_safe_relative_path("../other/src/lib.rs"));
    assert!(!is_safe_relative_path("/tmp/source.rs"));
    assert!(!is_safe_relative_path("macros\\source.rs"));
  }

  #[test]
  fn selector_fails_instead_of_returning_a_partial_rule_list() {
    let rules = (0..=MAX_RULE_RESULTS)
      .map(|index| json!({"id":format!("rule-{index}"),"path":format!("public/rules/{index}.md"),"summary":"Rule summary"}))
      .collect::<Vec<_>>();
    let output = serde_json::to_vec(&rules).expect("encode rule fixture");

    let result = format_summaries(&output, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");

    assert!(result.is_err_and(|error| error.to_string().contains("narrow")));
  }

  #[test]
  fn selector_fails_when_a_summary_is_missing() {
    let output = br#"[{"id":"rule-example","path":"public/rules/example.md"}]"#;

    let result = format_summaries(output, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");

    assert!(result.is_err_and(|error| error.to_string().contains("required fields")));
  }

  #[test]
  fn rule_source_and_selector_json_errors_retain_typed_causes() {
    let catalog = vec![json!({
      "id":"rule-example",
      "path":"public/rules/example.md",
      "summary":"Example",
      "source":"!",
      "active":true,
      "scope":{},
      "mapped_project":null
    })];
    let decode_error = select_catalog(&catalog, &json!({"project":"example"}), "commit")
      .expect_err("invalid source encoding should fail");
    assert!(matches!(&decode_error, RuleSelectionError::InvalidSourceEncoding(_)));
    assert!(
      StdError::source(&decode_error)
        .and_then(|source| source.downcast_ref::<Base64DecodeError>())
        .is_some()
    );

    let json_error = format_summaries(b"{", "commit").expect_err("invalid JSON should fail");
    assert!(matches!(&json_error, RuleSelectionError::InvalidResult(_)));
    assert!(
      StdError::source(&json_error)
        .and_then(|source| source.downcast_ref::<JsonError>())
        .is_some()
    );
    assert_eq!(json_error.to_string(), "rule selection returned an invalid result");
  }
}
