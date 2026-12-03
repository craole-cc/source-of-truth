//! Runs bounded, scope-aware rule selection against the active pristine snapshot.

use crate::{
  __internal::prelude::*,
  vault::MAX_PATH_BYTES,
};

const MAX_RULE_RESULTS: usize = 50;
const MAX_SELECTOR_OUTPUT_BYTES: usize = 128_000;
const SELECTOR_TIMEOUT_POLLS: usize = 200;

pub(super) fn select_summaries(
  vault_root: &Path,
  selector: &Path,
  project_map: &Path,
  arguments: &Value,
  snapshot_commit: &str,
) -> StdResult<Value, String> {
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

  let mut child = command.spawn().map_err(|_| "rule selector is unavailable".to_owned())?;
  let mut stdout = child
    .stdout
    .take()
    .ok_or_else(|| "rule selector output is unavailable".to_owned())?;
  let stdout_reader = thread::spawn(move || {
    let mut captured = Vec::with_capacity(MAX_SELECTOR_OUTPUT_BYTES + 1);
    let mut buffer = [0_u8; 8_192];
    loop {
      let count = stdout
        .read(&mut buffer)
        .map_err(|_| "could not read rule selector output".to_owned())?;
      if count == 0 {
        break;
      }
      let remaining = (MAX_SELECTOR_OUTPUT_BYTES + 1).saturating_sub(captured.len());
      captured.extend_from_slice(&buffer[..count.min(remaining)]);
    }
    Ok::<_, String>(captured)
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

  let output = child
    .wait_with_output()
    .map_err(|_| "rule selection could not collect its result".to_owned())?;
  let selector_stdout = stdout_reader
    .join()
    .map_err(|_| "rule selection output reader failed".to_owned())??;
  if !output.status.success() || selector_stdout.len() > MAX_SELECTOR_OUTPUT_BYTES {
    return Err("rule selection failed; check the active vault's rule metadata".into());
  }
  format_summaries(&selector_stdout, snapshot_commit)
}

fn format_summaries(selector_stdout: &[u8], snapshot_commit: &str) -> StdResult<Value, String> {
  let rules: Vec<Value> =
    serde_json::from_slice(selector_stdout).map_err(|_| "rule selection returned an invalid result".to_owned())?;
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
  let summary_text = format!("{count} matching rule summaries\n{summary_text}");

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

    assert!(result.is_err_and(|message| message.contains("narrow")));
  }

  #[test]
  fn selector_fails_when_a_summary_is_missing() {
    let output = br#"[{"id":"rule-example","path":"public/rules/example.md"}]"#;

    let result = format_summaries(output, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");

    assert!(result.is_err_and(|message| message.contains("required fields")));
  }
}
