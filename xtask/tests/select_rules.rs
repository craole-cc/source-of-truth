//! Exercise rule selection using isolated synthetic vaults.

use {
  base64::{
    Engine,
    engine::general_purpose::STANDARD,
  },
  serde_json::Value,
  std::{
    fs,
    path::PathBuf,
    process::{
      Command,
      Output,
    },
    sync::atomic::{
      AtomicUsize,
      Ordering,
    },
  },
};

struct Vault(PathBuf);

impl Vault {
  fn new() -> Self {
    static NEXT: AtomicUsize = AtomicUsize::new(0);
    let path = std::env::temp_dir().join(format!(
      "sot-select-rules-{}-{}",
      std::process::id(),
      NEXT.fetch_add(1, Ordering::Relaxed)
    ));
    fs::create_dir(&path).expect("create owned fixture");
    fs::write(path.join("map.json"), "{}").expect("write map");
    Self(path)
  }

  fn rule(&self, name: &str, scope: &str) -> PathBuf {
    let path = self.0.join(format!("public/rules/{name}.md"));
    fs::create_dir_all(path.parent().expect("parent")).expect("create rules");
    fs::write(
      &path,
      format!(
        "---\nid: rule-{name}\ntype: rule\nlifecycle: active\nscope: {scope}\nsummary: Test rule\n---\n\nBody.\n"
      ),
    )
    .expect("write rule");
    path
  }

  fn run(&self, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_select-rules"))
      .arg("--vault-root")
      .arg(&self.0)
      .arg("--project-map")
      .arg(self.0.join("map.json"))
      .args(args)
      .output()
      .expect("run selector")
  }

  fn select(&self, args: &[&str]) -> Value {
    let output = self.run(args);
    assert!(output.status.success(), "{}", String::from_utf8_lossy(&output.stderr));
    serde_json::from_slice(&output.stdout).expect("selection JSON")
  }
}

impl Drop for Vault {
  fn drop(&mut self) {
    let _ = fs::remove_dir_all(&self.0);
  }
}

#[test]
fn matches_explicit_dimensions_and_project_map() {
  let vault = Vault::new();
  vault.rule(
    "scoped",
    "{languages: [rust], paths: ['src/**/*.rs'], tasks: [edit], projects: [sample]}",
  );
  vault.rule("generic", "{languages: [rust], paths: [src/*.rs]}");
  fs::write(vault.0.join("map.json"), r#"{"rule-generic":"sample"}"#).expect("write map");
  let selected = vault.select(&[
    "--project",
    "sample",
    "--language",
    "rust",
    "--path",
    "src/main.rs",
    "--task",
    "edit",
  ]);
  assert_eq!(selected.as_array().expect("array").len(), 2);
  let nested = vault.select(&[
    "--project",
    "sample",
    "--language",
    "rust",
    "--path",
    "src/a/main.rs",
    "--task",
    "edit",
  ]);
  assert_eq!(nested[0]["id"], "rule-scoped");
  assert_eq!(nested.as_array().expect("array").len(), 1);
  let other = vault.select(&[
    "--project",
    "other",
    "--language",
    "rust",
    "--path",
    "src/main.rs",
    "--task",
    "edit",
  ]);
  assert_eq!(other, serde_json::json!([]));
}

#[test]
fn block_scopes_and_globs_match() {
  let vault = Vault::new();
  vault.rule(
    "block",
    "\n  languages: [rust]\n\n  paths:\n    - src/**/main.rs\n    - src/example,local.rs\n  projects:\n    - sample",
  );
  for path in ["src/main.rs", "src/a/main.rs", "src/example,local.rs"] {
    let selected = vault.select(&["--project", "sample", "--language", "rust", "--path", path]);
    assert_eq!(selected[0]["id"], "rule-block");
  }
  assert_eq!(
    vault.select(&["--project", "sample", "--language", "rust"]),
    serde_json::json!([])
  );
}

#[test]
fn catalog_captures_source_and_scope_without_decoding_body() {
  let vault = Vault::new();
  let path = vault.rule("catalog", "{languages: [rust], paths: [src/**/*.rs]}");
  let mut bytes = fs::read(&path).expect("read fixture");
  bytes.extend(std::iter::repeat_n(0xff, 70_000));
  fs::write(&path, &bytes).expect("write fixture");
  fs::write(vault.0.join("map.json"), r#"{"rule-catalog":"sample"}"#).expect("write map");
  let catalog = vault.select(&["--catalog"]);
  assert_eq!(catalog[0]["mapped_project"], "sample");
  assert_eq!(catalog[0]["scope"]["paths"], serde_json::json!(["src/**/*.rs"]));
  assert_eq!(
    STANDARD
      .decode(catalog[0]["source"].as_str().expect("base64"))
      .expect("decode"),
    bytes
  );
  let selected = vault.select(&["--project", "sample", "--language", "rust", "--path", "src/main.rs"]);
  assert_eq!(selected[0]["id"], "rule-catalog");
}

#[test]
fn rejects_invalid_metadata_even_when_unmatched() {
  let vault = Vault::new();
  let path = vault.rule("invalid", "{projects: [sample], languages: [rust]}");
  fs::write(vault.0.join("map.json"), r#"{"rule-invalid":"other"}"#).expect("write map");
  let output = vault.run(&["--project", "unrelated"]);
  assert!(!output.status.success());
  let stderr = String::from_utf8_lossy(&output.stderr);
  let diagnostic: Value =
    serde_json::from_str(stderr.trim().strip_prefix("Error: ").expect("error prefix")).expect("diagnostic JSON");
  assert_eq!(diagnostic["code"], "sot_selectors::rule");
  let mut text = fs::read_to_string(&path).expect("read");
  text = text.replace(
    "scope: {projects: [sample], languages: [rust]}",
    "scope: {languages: [rust], languages: [nix]}",
  );
  fs::write(path, text).expect("write");
  fs::write(vault.0.join("map.json"), "{}").expect("write map");
  assert!(!vault.run(&["--project", "sample"]).status.success());
}

#[test]
fn rejects_secret_summary_and_bad_paths() {
  let vault = Vault::new();
  let path = vault.rule("secret", "{languages: [rust]}");
  let text = fs::read_to_string(&path)
    .expect("read")
    .replace("Test rule", "ghp_ABCDEFGHIJKLMNOPQRSTUVWX");
  fs::write(path, text).expect("write");
  let output = vault.run(&["--project", "sample", "--language", "rust"]);
  assert!(!output.status.success());
  assert!(!String::from_utf8_lossy(&output.stderr).contains("ABCDEFGHIJKLMNOPQRSTUVWX"));
  assert!(
    !vault
      .run(&["--project", "sample", "--path", "../escape"])
      .status
      .success()
  );
  assert!(!vault.run(&["--project", "Bad"]).status.success());
  assert!(!vault.run(&["--project", "sample", "--limit", "52"]).status.success());
}

#[cfg(unix)]
#[test]
fn rejects_symlinked_entries_and_directories() {
  use std::os::unix::fs::symlink;

  let vault = Vault::new();
  let path = vault.rule("valid", "{languages: [rust]}");
  symlink(&path, path.parent().expect("parent").join("linked.md")).expect("link");
  assert!(
    !vault
      .run(&["--project", "sample", "--language", "rust"])
      .status
      .success()
  );
  fs::remove_file(path.parent().expect("parent").join("linked.md")).expect("remove link");
  symlink(&vault.0, path.parent().expect("parent").join("linked-dir")).expect("link directory");
  assert!(!vault.run(&["--catalog"]).status.success());
}

#[test]
fn catalog_enforces_source_limit() {
  let vault = Vault::new();
  let path = vault.rule("large", "{languages: [rust]}");
  let mut bytes = fs::read(&path).expect("read");
  bytes.resize(2_000_001, b'x');
  fs::write(path, bytes).expect("write");
  assert!(!vault.run(&["--catalog"]).status.success());
}

#[test]
fn rejects_duplicate_frontmatter_and_invalid_block_scope_forms() {
  let vault = Vault::new();
  let path = vault.rule("duplicate", "{languages: [rust]}");
  let text = fs::read_to_string(&path).expect("read fixture");
  fs::write(
    &path,
    text.replace(
      "scope: {languages: [rust]}",
      "scope: {languages: [rust]}\nscope: {projects: [sample]}",
    ),
  )
  .expect("write duplicate scope");
  assert!(!vault.run(&["--project", "sample"]).status.success());

  fs::write(
    &path,
    "---\nid: rule-duplicate\nid: rule-other\ntype: rule\nlifecycle: active\nscope: {languages: [rust]}\nsummary: Test rule\n---\nBody\n",
  )
  .expect("write duplicate key");
  assert!(!vault.run(&["--project", "sample"]).status.success());

  fs::write(
    path,
    "---\nid: rule-duplicate\ntype: rule\nlifecycle: active\nscope:\n  languages:\n    - rust\n    -\nsummary: Test rule\n---\nBody\n",
  )
  .expect("write malformed block scope");
  assert!(!vault.run(&["--project", "sample"]).status.success());
}

#[test]
fn validates_project_map_and_frontmatter_bounds() {
  let vault = Vault::new();
  let path = vault.rule("mapped", "{projects: [sample], languages: [rust]}");
  fs::write(vault.0.join("map.json"), r#"{"rule-mapped":"other"}"#).expect("write conflicting map");
  assert!(!vault.run(&["--project", "unrelated"]).status.success());

  fs::write(vault.0.join("map.json"), r#"{"bad-id":"sample"}"#).expect("write invalid map");
  assert!(!vault.run(&["--project", "sample"]).status.success());

  fs::write(vault.0.join("map.json"), "{}").expect("reset map");
  let mut bytes = b"---\n".to_vec();
  bytes.resize(65_537, b'x');
  fs::write(path, bytes).expect("write oversized frontmatter");
  assert!(!vault.run(&["--project", "sample"]).status.success());
}

#[test]
fn rejects_tree_over_scan_limit_without_partial_results() {
  let vault = Vault::new();
  for index in 0..2_050 {
    fs::create_dir_all(vault.0.join(format!("public/rules/d{index}"))).expect("create empty directory");
  }
  assert!(!vault.run(&["--project", "sample"]).status.success());
}
