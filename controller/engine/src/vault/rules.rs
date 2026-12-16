//! Runs bounded, scope-aware rule selection against the active pristine snapshot.

use crate::{
  __internal::prelude::*,
  vault::MAX_PATH_BYTES,
};

const MAX_RULE_RESULTS: usize = 50;
const MAX_SELECTOR_OUTPUT_BYTES: usize = 128_000;
const SELECTOR_TIMEOUT: Duration = Duration::from_secs(5);

type CatalogSelection = (Value, Vec<(String, Vec<u8>)>);
static RULE_SELECTION_WORKER: LazyLock<Arc<AtomicBool>> = LazyLock::new(|| Arc::new(AtomicBool::new(false)));

#[derive(Debug)]
enum WorkerError {
  Busy,
  Timeout,
  Spawn(IOError),
  Panicked,
}

struct WorkerGuard {
  gate: Arc<AtomicBool>,
  release_notifier: Option<SyncSender<()>>,
}

impl Drop for WorkerGuard {
  fn drop(&mut self) {
    self.gate.store(false, Ordering::Release);
    if let Some(notifier) = self.release_notifier.take() {
      let _ = notifier.send(());
    }
  }
}

#[allow(clippy::needless_pass_by_value)] // owning the gate is the worker API contract
fn run_bounded_worker<T, Work>(
  gate: Arc<AtomicBool>,
  timeout: Duration,
  release_notifier: Option<SyncSender<()>>,
  work: Work,
) -> StdResult<T, WorkerError>
where
  T: Send + 'static,
  Work: FnOnce() -> T + Send + 'static,
{
  if gate
    .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
    .is_err()
  {
    return Err(WorkerError::Busy);
  }
  let worker_gate = Arc::clone(&gate);
  let (sender, receiver) = sync_channel(1);
  let spawn = thread::Builder::new().name("rule-selector".into()).spawn(move || {
    let guard = WorkerGuard {
      gate: worker_gate,
      release_notifier,
    };
    let result = work();
    drop(guard);
    let _ = sender.send(result);
  });
  if let Err(source) = spawn {
    gate.store(false, Ordering::Release);
    return Err(WorkerError::Spawn(source));
  }
  match receiver.recv_timeout(timeout) {
    Ok(result) => Ok(result),
    Err(RecvTimeoutError::Timeout) => Err(WorkerError::Timeout),
    Err(RecvTimeoutError::Disconnected) => Err(WorkerError::Panicked),
  }
}

pub(super) fn select_summaries(
  vault_root: &Path,
  project_map: &Path,
  arguments: &Value,
  snapshot_commit: &str,
) -> Result<Value> {
  let project = required_string(arguments, "project", 128)?;
  if !is_project_slug(project) {
    return Err(Error::RuleSelectionInvalid {
      message: "project must be a lowercase hyphen-separated slug".into(),
    });
  }
  let language = optional_string(arguments, "language", 64)?;
  let source_path = optional_string(arguments, "path", MAX_PATH_BYTES)?;
  let task = optional_string(arguments, "task", 128)?;
  if source_path.is_some_and(|path| !is_safe_relative_path(path)) {
    return Err(Error::RuleSelectionInvalid {
      message: "path must be a project-relative POSIX path".into(),
    });
  }

  let vault_root = vault_root.to_path_buf();
  let project_map = project_map.to_path_buf();
  let project = project.to_owned();
  let language = language.map(str::to_owned);
  let source_path = source_path.map(str::to_owned);
  let task = task.map(str::to_owned);
  let selected = run_bounded_worker(Arc::clone(&RULE_SELECTION_WORKER), SELECTOR_TIMEOUT, None, move || {
    run_rule_selection(&RuleSelectionRequest {
      vault: &vault_root,
      map: &project_map,
      project: Some(&project),
      language: language.as_deref(),
      source_path: source_path.as_deref(),
      task: task.as_deref(),
      limit: MAX_RULE_RESULTS + 1,
      catalog: false,
    })
  })
  .map_err(|error| match error {
    WorkerError::Busy => Error::RuleSelectionInvalid {
      message: "another rule selection is still finishing".into(),
    },
    WorkerError::Timeout => Error::RuleSelectionInvalid {
      message: "rule selection exceeded its time limit".into(),
    },
    WorkerError::Spawn(source) => Error::RuleSelectorSpawn { source },
    WorkerError::Panicked => Error::RuleSelectorOutputPanicked,
  })?
  .map_err(|source| Error::RuleScopeMatch { source })?;
  let selector_stdout = serde_json::to_vec(&selected).map_err(|source| Error::RuleInvalidResult { source })?;
  if selector_stdout.len() > MAX_SELECTOR_OUTPUT_BYTES {
    return Err(Error::RuleSelectionInvalid {
      message: "rule selection exceeded its output size limit".into(),
    });
  }
  format_summaries(&selector_stdout, snapshot_commit)
}

/// Selects from the immutable metadata captured by the isolated preparation helper.
#[allow(clippy::too_many_lines)] // selection rules read as one table; splitting hides the match arms
pub(super) fn select_catalog(catalog: &[Value], arguments: &Value, commit: &str) -> Result<CatalogSelection> {
  let object = arguments.as_object().ok_or_else(|| Error::RuleSelectionInvalid {
    message: "rule selection arguments must be an object".into(),
  })?;
  if object
    .keys()
    .any(|key| !matches!(key.as_str(), "project" | "language" | "path" | "task"))
  {
    return Err(Error::RuleSelectionInvalid {
      message: "rule selection has unsupported arguments".into(),
    });
  }
  let project = required_string(arguments, "project", 128)?;
  if !is_project_slug(project) {
    return Err(Error::RuleSelectionInvalid {
      message: "project must be a lowercase hyphen-separated slug".into(),
    });
  }
  let language = optional_string(arguments, "language", 64)?;
  let path = optional_string(arguments, "path", MAX_PATH_BYTES)?;
  let task = optional_string(arguments, "task", 128)?;
  if path.is_some_and(|value| !is_safe_relative_path(value)) {
    return Err(Error::RuleSelectionInvalid {
      message: "path must be a project-relative POSIX path".into(),
    });
  }
  let mut rules = Vec::new();
  let mut sources = Vec::new();
  let mut budget = MATCH_BUDGET;
  for entry in catalog {
    let source_path = entry
      .get("path")
      .and_then(Value::as_str)
      .ok_or_else(|| Error::RuleSelectionInvalid {
        message: "invalid rule path".into(),
      })?;
    if !source_path.starts_with("public/rules/") || !is_safe_relative_path(source_path) {
      return Err(Error::RuleSelectionInvalid {
        message: "invalid public rule path".into(),
      });
    }
    let source = entry
      .get("source")
      .and_then(Value::as_str)
      .ok_or_else(|| Error::RuleSelectionInvalid {
        message: "missing rule source".into(),
      })?;
    let source = BASE64_STANDARD
      .decode(source)
      .map_err(|source| Error::RuleSourceEncoding { source })?;
    sources.push((source_path.trim_start_matches("public/").to_owned(), source));
    let active = entry
      .get("active")
      .and_then(Value::as_bool)
      .ok_or_else(|| Error::RuleSelectionInvalid {
        message: "invalid rule status".into(),
      })?;
    if !active {
      continue;
    }
    let scope = entry
      .get("scope")
      .filter(|value| value.is_object())
      .ok_or_else(|| Error::RuleSelectionInvalid {
        message: "invalid rule catalog scope".into(),
      })?;
    let scope: Scope = serde_json::from_value(scope.clone()).map_err(|source| Error::RuleInvalidResult { source })?;
    if scope
      .keys()
      .any(|key| !matches!(key.as_str(), "projects" | "languages" | "paths" | "tasks"))
    {
      return Err(Error::RuleSelectionInvalid {
        message: "invalid rule catalog scope".into(),
      });
    }
    let mapped_project = match entry.get("mapped_project") {
      None | Some(Value::Null) => None,
      Some(value) => Some(value.as_str().ok_or_else(|| Error::RuleSelectionInvalid {
        message: "invalid mapped project".into(),
      })?),
    };
    let matches = matches_scope(
      &scope,
      mapped_project,
      SelectorContext {
        project,
        language,
        path,
        task,
      },
      &mut budget,
    )
    .map_err(|source| Error::RuleScopeMatch { source })?;
    if matches {
      let id = entry
        .get("id")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::RuleSelectionInvalid {
          message: "invalid rule ID".into(),
        })?;
      let path = entry
        .get("path")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::RuleSelectionInvalid {
          message: "invalid rule path".into(),
        })?;
      let summary = entry
        .get("summary")
        .and_then(Value::as_str)
        .ok_or_else(|| Error::RuleSelectionInvalid {
          message: "invalid rule summary".into(),
        })?;
      if !path.starts_with("public/rules/") || !is_safe_relative_path(path) {
        return Err(Error::RuleSelectionInvalid {
          message: "invalid public rule path".into(),
        });
      }
      rules.push(json!({"id":id,"path":path,"summary":summary}));
      if rules.len() > MAX_RULE_RESULTS {
        return Err(Error::RuleTooManyMatches);
      }
    }
  }
  let bytes = serde_json::to_vec(&rules).map_err(|source| Error::RuleEncodeSummaries { source })?;
  Ok((format_summaries(&bytes, commit)?, sources))
}

fn format_summaries(selector_stdout: &[u8], snapshot_commit: &str) -> Result<Value> {
  let rules: Vec<Value> =
    serde_json::from_slice(selector_stdout).map_err(|source| Error::RuleInvalidResult { source })?;
  if rules.len() > MAX_RULE_RESULTS {
    return Err(Error::RuleTooManyMatches);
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
        _ => Err(Error::RuleSummaryMissingFields),
      }
    })
    .collect::<Result<Vec<_>>>()?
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

fn required_string<'a>(arguments: &'a Value, name: &str, limit: usize) -> Result<&'a str> {
  let value = arguments
    .get(name)
    .and_then(Value::as_str)
    .ok_or_else(|| Error::RuleArgumentNotString { name: name.to_owned() })?;
  if value.is_empty() || value.len() > limit || value.contains('\0') {
    return Err(Error::RuleArgumentInvalid { name: name.to_owned() });
  }
  Ok(value)
}

fn optional_string<'a>(arguments: &'a Value, name: &str, limit: usize) -> Result<Option<&'a str>> {
  let Some(value) = arguments.get(name) else {
    return Ok(None);
  };
  let value = value
    .as_str()
    .ok_or_else(|| Error::RuleArgumentNotString { name: name.to_owned() })?;
  if value.is_empty() || value.len() > limit || value.contains('\0') {
    return Err(Error::RuleArgumentInvalid { name: name.to_owned() });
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
  fn bounded_worker_times_out_and_rejects_concurrent_work() {
    let gate = Arc::new(AtomicBool::new(false));
    let (started_sender, started_receiver) = sync_channel(1);
    let (release_sender, release_receiver) = sync_channel(1);
    let (completed_sender, completed_receiver) = sync_channel(1);
    assert!(matches!(
      run_bounded_worker(Arc::clone(&gate), Duration::ZERO, Some(completed_sender), move || {
        started_sender.send(()).expect("notify that worker started");
        release_receiver.recv().expect("wait for test release");
      }),
      Err(WorkerError::Timeout)
    ));
    assert!(matches!(
      run_bounded_worker(Arc::clone(&gate), Duration::from_secs(1), None, || ()),
      Err(WorkerError::Busy)
    ));
    started_receiver
      .recv_timeout(Duration::from_secs(5))
      .expect("timed-out worker started");
    release_sender.send(()).expect("release timed-out worker");
    completed_receiver
      .recv_timeout(Duration::from_secs(5))
      .expect("worker guard released the gate");
    assert_eq!(
      run_bounded_worker(Arc::clone(&gate), Duration::from_secs(1), None, || 7).expect("worker is released"),
      7
    );
    assert!(
      !gate.load(Ordering::Acquire),
      "successful return observes a released worker gate"
    );
  }

  #[cfg(unix)]
  #[test]
  fn selector_reads_vault_and_map_with_non_utf8_paths() {
    use std::os::unix::ffi::OsStringExt;

    let root = temp_dir().join(format!(
      "rules-non-utf8-{}",
      SystemTime::now().duration_since(UNIX_EPOCH).unwrap().as_nanos()
    ));
    let vault = root.join(OsString::from_vec(b"vault-\xff".to_vec()));
    let project_map = root.join(OsString::from_vec(b"map-\xfe.json".to_vec()));
    let rules = vault.join("public/rules/rust");
    create_dir_all(&rules).expect("create non-UTF-8 vault directory");
    write(&project_map, b"{}").expect("write project map");
    write(
      rules.join("core.md"),
      "---\nid: rule-rust-core\ntype: rule\nlifecycle: active\nvisibility: public\nscope: {languages: [rust]}\nsummary: Rust core\n---\n\nCore body.\n",
    )
    .expect("write rule");

    let selected = select_summaries(
      &vault,
      &project_map,
      &json!({"project":configuration::APP_SLUG,"language":"rust"}),
      &"a".repeat(40),
    )
    .expect("select through non-UTF-8 filesystem paths");
    assert_eq!(
      selected["structuredContent"]["rules"].as_array().expect("rules").len(),
      1
    );
    remove_dir_all(root).expect("remove non-UTF-8 path fixture");
  }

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
      let scope: Scope = std::iter::once(("paths".to_owned(), vec![pattern.to_owned()])).collect();
      assert_eq!(
        matches_scope(
          &scope,
          None,
          SelectorContext {
            project: configuration::APP_SLUG,
            language: None,
            path: Some(path),
            task: None
          },
          &mut MATCH_BUDGET.clone(),
        )
        .expect("match scope"),
        expected,
        "{path} {pattern}"
      );
    }
    let catalog = vec![
      json!({"id":"rule-one","path":"public/rules/one.md","summary":"One", "source":"", "active":true,
        "scope":{"projects":[configuration::APP_SLUG],"languages":["rust"],"paths":["src/**/*.rs"]},"mapped_project":null}),
      json!({"id":"rule-one","path":"public/rules/two.md","summary":"Two", "source":"", "active":true,
        "scope":{"languages":["rust"]},"mapped_project":"other"}),
      json!({"path":"public/rules/inactive.md","source":"", "active":false}),
    ];
    let (selected, sources) = select_catalog(
      &catalog,
      &json!({"project":configuration::APP_SLUG,"language":"rust","path":"src/main.rs"}),
      "abc",
    )
    .expect("select");
    assert_eq!(
      selected["structuredContent"]["rules"].as_array().expect("rules").len(),
      1
    );
    assert_eq!(sources.len(), 3);
    let (missing, _) = select_catalog(&catalog, &json!({"project":configuration::APP_SLUG}), "abc").expect("select");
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
        &json!({"project":configuration::APP_SLUG,"visibility":"private"}),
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
    for invalid in ["", "../neutral-project", "NeutralProject", "neutral--project"] {
      assert!(!is_project_slug(invalid));
    }
    assert!(is_project_slug(configuration::APP_SLUG));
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

    assert!(matches!(result, Err(Error::RuleTooManyMatches)));
  }

  #[test]
  fn selector_fails_when_a_summary_is_missing() {
    let output = br#"[{"id":"rule-example","path":"public/rules/example.md"}]"#;

    let result = format_summaries(output, "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa");

    assert!(matches!(result, Err(Error::RuleSummaryMissingFields)));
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
    assert!(matches!(&decode_error, Error::RuleSourceEncoding { .. }));
    assert!(
      StdError::source(&decode_error)
        .and_then(|source| source.downcast_ref::<Base64DecodeError>())
        .is_some()
    );

    let json_error = format_summaries(b"{", "commit").expect_err("invalid JSON should fail");
    assert!(matches!(&json_error, Error::RuleInvalidResult { .. }));
    assert!(
      StdError::source(&json_error)
        .and_then(|source| source.downcast_ref::<JsonError>())
        .is_some()
    );
    assert_eq!(json_error.to_string(), "rule selection returned an invalid result");
  }
}
