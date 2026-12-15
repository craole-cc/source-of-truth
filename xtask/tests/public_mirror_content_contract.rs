use std::{
  fs,
  path::{
    Path,
    PathBuf,
  },
  process::{
    Command,
    Output,
  },
};

fn run(vault: &Path) -> Output {
  Command::new(env!("CARGO_BIN_EXE_public-mirror-content-contract"))
    .arg("--vault-root")
    .arg(vault)
    .output()
    .expect("contract binary should run")
}

fn stdout_json(output: &Output) -> serde_json::Value {
  assert!(
    output.status.success(),
    "stderr: {}",
    String::from_utf8_lossy(&output.stderr)
  );
  serde_json::from_slice(&output.stdout).expect("stdout should be JSON")
}

fn markdown_files(dir: &Path, root: &Path, found: &mut Vec<String>) {
  let mut entries: Vec<PathBuf> = fs::read_dir(dir)
    .expect("read test directory")
    .map(|e| e.expect("entry").path())
    .collect();
  entries.sort();
  for path in entries {
    if path.is_dir() {
      markdown_files(&path, root, found);
    } else if path.extension().is_some_and(|ext| ext == "md") {
      found.push(
        path
          .strip_prefix(root)
          .expect("relative")
          .to_string_lossy()
          .replace('\\', "/"),
      );
    }
  }
}

#[test]
fn sample_vault_entries_are_fully_classified() {
  let repo = Path::new(env!("CARGO_MANIFEST_DIR")).parent().expect("repo root");
  let public = repo.join("content/public");
  let value = stdout_json(&run(&public));

  let mut enumerated = Vec::new();
  markdown_files(&public, &public, &mut enumerated);
  enumerated.sort();

  assert_eq!(value["count"].as_u64().expect("count"), enumerated.len() as u64);
  assert_eq!(value["unsupported"], serde_json::json!([]));
  // Every entry's source permalink is classifiable, templates included.
  assert_eq!(value["unclassified"], serde_json::json!([]));

  // Only placeholder templates may fail plain parsing, and every entry
  // outside `_templates/` must parse cleanly. This stays true if a
  // template is added or starts parsing cleanly.
  let parse_error_paths: Vec<&str> = value["parse_errors"]
    .as_array()
    .expect("parse errors")
    .iter()
    .map(|entry| entry.as_str().expect("error line"))
    .map(|line| line.split_once(": ").expect("path prefix").0)
    .collect();
  assert!(
    parse_error_paths
      .iter()
      .all(|path| path.starts_with("public/_templates/")),
    "unexpected parse errors: {parse_error_paths:?}"
  );
  assert!(
    !parse_error_paths.is_empty(),
    "sample templates should fail plain parsing"
  );
}

#[test]
fn audit_reports_unsupported_paths_and_parse_errors() {
  let dir = std::env::temp_dir().join(format!("sot-xtask-contract-test-{}", std::process::id()));
  let _ = fs::remove_dir_all(&dir);
  fs::create_dir_all(dir.join("public")).expect("create public dir");
  fs::write(dir.join("public/valid.md"), "---\ntitle: Valid\n---\n\nBody\n").expect("write valid");
  fs::write(dir.join("public/Bad Name.md"), "---\ntitle: Bad\n---\n\nBody\n").expect("write bad path");
  fs::write(dir.join("public/broken.md"), "---\ntitle: Broken\n").expect("write broken");

  let value = stdout_json(&run(&dir));
  assert_eq!(value["count"], 3);
  assert_eq!(value["unsupported"], serde_json::json!(["public/Bad Name.md"]));
  assert_eq!(
    value["unclassified"],
    serde_json::json!(["public/Bad Name.md", "public/broken.md"])
  );
  let errors = value["parse_errors"].as_array().expect("parse errors");
  assert_eq!(errors.len(), 1);
  assert!(errors[0].as_str().expect("error").starts_with("public/broken.md: "));
  fs::remove_dir_all(&dir).ok();
}
