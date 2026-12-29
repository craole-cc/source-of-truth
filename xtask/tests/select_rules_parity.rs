//! Parity ports of `tests/select_rules.py`, case for case. The Python suite
//! drove the retired `build/select-rules.py` module functions; these drive the Rust
//! `select-rules` bin (the port). Test names mirror the Python names minus the
//! `test_` prefix.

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
  sync::atomic::{
    AtomicUsize,
    Ordering,
  },
};

const MAX_CATALOG_SOURCE_BYTES: usize = 3_000_000;

fn repo_root() -> PathBuf {
  Path::new(env!("CARGO_MANIFEST_DIR"))
    .parent()
    .expect("workspace parent")
    .to_path_buf()
}

fn temp_vault(name: &str) -> PathBuf {
  static NEXT: AtomicUsize = AtomicUsize::new(0);
  let dir = std::env::temp_dir().join(format!(
    "select-rules-parity-{name}-{}-{}",
    std::process::id(),
    NEXT.fetch_add(1, Ordering::Relaxed)
  ));
  let _ = fs::remove_dir_all(&dir);
  fs::create_dir_all(dir.join("public/rules/rust")).expect("create rules dir");
  dir
}

fn write_rule(vault: &Path, name: &str, scope: &str) -> PathBuf {
  let entry = vault.join("public/rules/rust").join(format!("{name}.md"));
  fs::create_dir_all(entry.parent().expect("parent")).expect("create rules");
  fs::write(
    &entry,
    format!("---\nid: rule-{name}\ntype: rule\nlifecycle: active\nscope: {scope}\nsummary: Test rule\n---\n\nBody.\n"),
  )
  .expect("write rule");
  entry
}

fn write_map(name: &str, json: &str) -> PathBuf {
  let path = std::env::temp_dir().join(format!("select-rules-parity-map-{name}-{}.json", std::process::id()));
  fs::write(&path, json).expect("write map");
  path
}

fn select(vault: &Path, args: &[&str]) -> Output {
  Command::new(env!("CARGO_BIN_EXE_select-rules"))
    .arg("--vault-root")
    .arg(vault)
    .args(args)
    .output()
    .expect("select-rules binary should run")
}

fn pick(vault: &Path, args: &[&str]) -> serde_json::Value {
  let output = select(vault, args);
  assert!(
    output.status.success(),
    "stderr: {}",
    String::from_utf8_lossy(&output.stderr)
  );
  serde_json::from_slice(&output.stdout).expect("selection JSON")
}

fn fails(vault: &Path, args: &[&str], message: &str) {
  let output = select(vault, args);
  assert!(!output.status.success(), "expected failure for {args:?}");
  let stderr = String::from_utf8_lossy(&output.stderr);
  assert!(stderr.contains(message), "stderr {stderr:?} should contain {message:?}");
}

fn ids(value: &serde_json::Value) -> Vec<String> {
  value
    .as_array()
    .expect("array")
    .iter()
    .map(|rule| rule["id"].as_str().expect("id").to_string())
    .collect()
}

fn pad(entry: &Path, total: usize) {
  let mut bytes = fs::read(entry).expect("read fixture");
  while bytes.len() < total {
    bytes.push(b'x');
  }
  bytes.truncate(total);
  fs::write(entry, bytes).expect("pad fixture");
}

fn base64_decode(text: &str) -> Vec<u8> {
  const ALPHABET: &[u8] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
  let mut out = Vec::new();
  let mut buffer = 0_u32;
  let mut bits = 0_u32;
  for byte in text.bytes().filter(|byte| *byte != b'=') {
    let position = ALPHABET
      .iter()
      .position(|candidate| *candidate == byte)
      .expect("base64");
    let value = u32::try_from(position).expect("base64 alphabet index fits in u32");
    buffer = (buffer << 6) | value;
    bits += 6;
    if bits >= 8 {
      bits -= 8;
      out.push(u8::try_from((buffer >> bits) & 0xff).expect("base64 byte fits in u8"));
    }
  }
  out
}

#[test]
fn public_catalog_bounds_aggregate_source_bytes() {
  let vault = temp_vault("catalog-aggregate");
  let first = write_rule(&vault, "first", "{languages: [rust]}");
  let second = write_rule(&vault, "second", "{languages: [rust]}");
  let map = write_map("empty", "{}");
  // Exactly at the aggregate source limit the catalog succeeds.
  pad(&first, 1_500_000);
  pad(&second, 1_500_000);
  let catalog = pick(&vault, &["--project-map", map.to_str().expect("map"), "--catalog"]);
  assert_eq!(catalog.as_array().expect("array").len(), 2);
  // One byte past it fails closed.
  pad(&second, 1_500_001);
  fails(
    &vault,
    &["--project-map", map.to_str().expect("map"), "--catalog"],
    "aggregate source byte limit",
  );
  let _ = MAX_CATALOG_SOURCE_BYTES;
  fs::remove_dir_all(&vault).ok();
  fs::remove_file(&map).ok();
}

#[test]
fn public_catalog_captures_scope_and_all_note_bytes() {
  let vault = temp_vault("catalog-capture");
  let rule = write_rule(&vault, "fixture", "{languages: [rust], paths: [src/**/*.rs]}");
  let inactive = write_rule(&vault, "inactive", "{languages: [rust]}");
  fs::write(
    &inactive,
    fs::read_to_string(&inactive)
      .unwrap()
      .replace("lifecycle: active", "lifecycle: deprecated"),
  )
  .expect("deactivate");
  let map = write_map("mapped", "{\"rule-fixture\": \"sample-project\"}");
  let catalog = pick(&vault, &["--project-map", map.to_str().expect("map"), "--catalog"]);
  assert_eq!(catalog.as_array().expect("array").len(), 2);
  let active = catalog
    .as_array()
    .unwrap()
    .iter()
    .find(|item| item["active"] == true)
    .expect("active record");
  assert_eq!(
    base64_decode(active["source"].as_str().expect("source")),
    fs::read(&rule).expect("rule bytes")
  );
  assert_eq!(active["scope"]["paths"], serde_json::json!(["src/**/*.rs"]));
  assert_eq!(active["mapped_project"], "sample-project");
  assert!(catalog.as_array().unwrap().iter().any(|item| item["active"] == false));
  fs::remove_dir_all(&vault).ok();
  fs::remove_file(&map).ok();
}

#[test]
fn public_guides_follow_their_published_scopes() {
  let vault = repo_root().join("notes");
  let map = write_map("guides", "{}");
  for (path, scoped_rule) in [
    ("Libraries/nix/example.nix", "rule-nix-libraries"),
    ("Modules/nix/default.nix", "rule-nix-modules"),
    ("API/nix/lib.nix", "rule-nix-api"),
  ] {
    let selected = pick(
      &vault,
      &[
        "--project-map",
        map.to_str().expect("map"),
        "--project",
        "example-project",
        "--language",
        "nix",
        "--path",
        path,
      ],
    );
    assert!(
      ids(&selected).iter().any(|i| i == scoped_rule),
      "{path} selects {scoped_rule}"
    );
    let unrelated = pick(
      &vault,
      &[
        "--project-map",
        map.to_str().expect("map"),
        "--project",
        "example-project",
        "--language",
        "nix",
        "--path",
        "other/file.nix",
      ],
    );
    assert!(!ids(&unrelated).iter().any(|i| i == scoped_rule), "{path} scoped away");
    assert!(ids(&selected).iter().any(|i| i == "rule-nix-shared"));
  }
  let shell = pick(
    &vault,
    &[
      "--project-map",
      map.to_str().expect("map"),
      "--project",
      "example-project",
      "--language",
      "shell",
      "--path",
      "build/check.sh",
    ],
  );
  assert!(ids(&shell).iter().any(|i| i == "rule-shell-style"));
  fs::remove_file(&map).ok();
}

#[test]
fn project_scoped_path_rule_requires_exact_project() {
  let vault = temp_vault("project-exact");
  write_rule(
    &vault,
    "private",
    "{languages: [rust], paths: [macros/**/*.rs], projects: [sample-project]}",
  );
  let map = write_map("exact", "{}");
  let selected = pick(
    &vault,
    &[
      "--project-map",
      map.to_str().expect("map"),
      "--project",
      "sample-project",
      "--language",
      "rust",
      "--path",
      "macros/tree.rs",
    ],
  );
  let other = pick(
    &vault,
    &[
      "--project-map",
      map.to_str().expect("map"),
      "--project",
      "other-project",
      "--language",
      "rust",
      "--path",
      "macros/tree.rs",
    ],
  );
  assert_eq!(ids(&selected), ["rule-private"]);
  assert_eq!(ids(&other), Vec::<String>::new());
  fs::remove_dir_all(&vault).ok();
  fs::remove_file(&map).ok();
}

#[test]
fn path_rule_without_project_restriction_is_generic() {
  let vault = temp_vault("generic");
  write_rule(&vault, "generic", "{languages: [rust], paths: [src/**/*.rs]}");
  let map = write_map("generic", "{}");
  let selected = pick(
    &vault,
    &[
      "--project-map",
      map.to_str().expect("map"),
      "--project",
      "other-project",
      "--language",
      "rust",
      "--path",
      "src/main.rs",
    ],
  );
  assert_eq!(ids(&selected), ["rule-generic"]);
  fs::remove_dir_all(&vault).ok();
  fs::remove_file(&map).ok();
}

#[test]
fn legacy_path_rule_uses_explicit_project_map() {
  let vault = temp_vault("legacy-map");
  write_rule(&vault, "legacy", "{languages: [rust], paths: [macros/**/*.rs]}");
  let map = write_map("legacy", "{\"rule-legacy\": \"sample-project\"}");
  let selected = pick(
    &vault,
    &[
      "--project-map",
      map.to_str().expect("map"),
      "--project",
      "sample-project",
      "--language",
      "rust",
      "--path",
      "macros/tree.rs",
    ],
  );
  let other = pick(
    &vault,
    &[
      "--project-map",
      map.to_str().expect("map"),
      "--project",
      "other-project",
      "--language",
      "rust",
      "--path",
      "macros/tree.rs",
    ],
  );
  assert_eq!(ids(&selected), ["rule-legacy"]);
  assert_eq!(ids(&other), Vec::<String>::new());
  fs::remove_dir_all(&vault).ok();
  fs::remove_file(&map).ok();
}

#[test]
fn missing_context_does_not_match_scoped_dimensions() {
  let vault = temp_vault("missing-context");
  write_rule(&vault, "language", "{languages: [rust]}");
  let map = write_map("missing", "{}");
  let selected = pick(
    &vault,
    &["--project-map", map.to_str().expect("map"), "--project", "project"],
  );
  assert_eq!(ids(&selected), Vec::<String>::new());
  fs::remove_dir_all(&vault).ok();
  fs::remove_file(&map).ok();
}

#[test]
fn project_map_conflict_fails_closed() {
  let vault = temp_vault("map-conflict");
  write_rule(&vault, "conflict", "{projects: [project]}");
  let map = write_map("conflict", "{\"rule-conflict\": \"another-project\"}");
  fails(
    &vault,
    &["--project-map", map.to_str().expect("map"), "--project", "project"],
    "conflicts with scope.projects",
  );
  fs::remove_dir_all(&vault).ok();
  fs::remove_file(&map).ok();
}

#[test]
fn project_map_narrows_a_multi_project_scope() {
  let vault = temp_vault("map-narrows");
  write_rule(&vault, "mapped", "{projects: [sample-project, other-project]}");
  let map = write_map("narrows", "{\"rule-mapped\": \"sample-project\"}");
  let mapped = pick(
    &vault,
    &[
      "--project-map",
      map.to_str().expect("map"),
      "--project",
      "sample-project",
    ],
  );
  let other = pick(
    &vault,
    &[
      "--project-map",
      map.to_str().expect("map"),
      "--project",
      "other-project",
    ],
  );
  assert_eq!(ids(&mapped), ["rule-mapped"]);
  assert_eq!(ids(&other), Vec::<String>::new());
  fs::remove_dir_all(&vault).ok();
  fs::remove_file(&map).ok();
}

#[test]
fn quoted_and_multi_item_inline_lists_are_supported() {
  let vault = temp_vault("inline-lists");
  write_rule(
    &vault,
    "multiple",
    "{languages: ['rust', nix], paths: ['src/**/main.rs', 'bin/*.rs']}",
  );
  let map = write_map("inline", "{}");
  let selected = pick(
    &vault,
    &[
      "--project-map",
      map.to_str().expect("map"),
      "--project",
      "project",
      "--language",
      "rust",
      "--path",
      "src/a/main.rs",
    ],
  );
  assert_eq!(ids(&selected), ["rule-multiple"]);
  fs::remove_dir_all(&vault).ok();
  fs::remove_file(&map).ok();
}

#[test]
fn block_lists_are_supported() {
  let vault = temp_vault("block-lists");
  let entry = write_rule(&vault, "block", "{}");
  fs::write(
    &entry,
    fs::read_to_string(&entry).unwrap().replace(
      "scope: {}",
      "scope:\n  languages:\n    - rust\n  projects:\n    - sample-project",
    ),
  )
  .expect("block scope");
  let map = write_map("block", "{}");
  let selected = pick(
    &vault,
    &[
      "--project-map",
      map.to_str().expect("map"),
      "--project",
      "sample-project",
      "--language",
      "rust",
    ],
  );
  assert_eq!(ids(&selected), ["rule-block"]);
  fs::remove_dir_all(&vault).ok();
  fs::remove_file(&map).ok();
}

#[test]
fn blank_lines_preserve_block_scope_and_list_items() {
  let vault = temp_vault("blank-lines");
  write_rule(
    &vault,
    "spaced",
    "\n  languages: [rust]\n\n  projects:\n    - sample-project\n\n    - another-project",
  );
  let map = write_map("spaced", "{}");
  for project in ["sample-project", "another-project"] {
    let selected = pick(
      &vault,
      &[
        "--project-map",
        map.to_str().expect("map"),
        "--project",
        project,
        "--language",
        "rust",
      ],
    );
    assert_eq!(ids(&selected), ["rule-spaced"], "scoped for {project}");
  }
  let unrelated = pick(
    &vault,
    &[
      "--project-map",
      map.to_str().expect("map"),
      "--project",
      "unrelated-project",
      "--language",
      "rust",
    ],
  );
  assert_eq!(ids(&unrelated), Vec::<String>::new());
  fs::remove_dir_all(&vault).ok();
  fs::remove_file(&map).ok();
}

#[test]
fn duplicate_top_level_scope_fails_closed() {
  let vault = temp_vault("dup-scope");
  write_rule(
    &vault,
    "duplicate",
    "{languages: [rust]}\nscope: {projects: [sample-project]}",
  );
  let map = write_map("dup", "{}");
  fails(
    &vault,
    &[
      "--project-map",
      map.to_str().expect("map"),
      "--project",
      "unrelated-project",
      "--language",
      "rust",
    ],
    "duplicate frontmatter key: scope",
  );
  fs::remove_dir_all(&vault).ok();
  fs::remove_file(&map).ok();
}

#[test]
fn commas_in_block_list_items_are_literal() {
  let vault = temp_vault("comma-items");
  write_rule(&vault, "comma", "\n  paths:\n    - src/example,local.rs");
  let map = write_map("comma", "{}");
  let selected = pick(
    &vault,
    &[
      "--project-map",
      map.to_str().expect("map"),
      "--project",
      "project",
      "--path",
      "src/example,local.rs",
    ],
  );
  assert_eq!(ids(&selected), ["rule-comma"]);
  let prefix = pick(
    &vault,
    &[
      "--project-map",
      map.to_str().expect("map"),
      "--project",
      "project",
      "--path",
      "src/example",
    ],
  );
  assert_eq!(ids(&prefix), Vec::<String>::new());
  fs::remove_dir_all(&vault).ok();
  fs::remove_file(&map).ok();
}

#[test]
fn malformed_block_scope_fails_closed() {
  for scope in ["", "\n projects: [sample-project]"] {
    let vault = temp_vault("bad-scope");
    write_rule(&vault, "invalid", scope);
    let map = write_map("bad-scope", "{}");
    let output = select(
      &vault,
      &[
        "--project-map",
        map.to_str().expect("map"),
        "--project",
        "unrelated-project",
        "--language",
        "rust",
      ],
    );
    assert!(!output.status.success(), "scope {scope:?} must fail");
    fs::remove_dir_all(&vault).ok();
    fs::remove_file(&map).ok();
  }
}

#[test]
fn invalid_project_slug_fails_closed() {
  let vault = temp_vault("bad-slug");
  write_rule(&vault, "invalid", "{projects: [SourceOfTruth]}");
  let map = write_map("slug", "{}");
  fails(
    &vault,
    &[
      "--project-map",
      map.to_str().expect("map"),
      "--project",
      "sample-project",
    ],
    "lowercase",
  );
  fs::remove_dir_all(&vault).ok();
  fs::remove_file(&map).ok();
}

#[test]
fn secret_like_summary_is_not_delivered() {
  let vault = temp_vault("secret-summary");
  let entry = write_rule(&vault, "secret", "{languages: [rust]}");
  fs::write(
    &entry,
    fs::read_to_string(&entry)
      .unwrap()
      .replace("summary: Test rule", "summary: ghp_ABCDEFGHIJKLMNOPQRSTUVWX"),
  )
  .expect("secret summary");
  let map = write_map("secret", "{}");
  fails(
    &vault,
    &[
      "--project-map",
      map.to_str().expect("map"),
      "--project",
      "project",
      "--language",
      "rust",
    ],
    "secret-like",
  );
  fs::remove_dir_all(&vault).ok();
  fs::remove_file(&map).ok();
}

#[test]
fn single_star_does_not_cross_a_path_separator() {
  let vault = temp_vault("glob-stars");
  write_rule(&vault, "star", "{languages: [rust], paths: [src/*.rs]}");
  write_rule(&vault, "globstar", "{languages: [rust], paths: [src/**/*.rs]}");
  let map = write_map("glob", "{}");
  let shallow = ids(&pick(
    &vault,
    &[
      "--project-map",
      map.to_str().expect("map"),
      "--project",
      "project",
      "--language",
      "rust",
      "--path",
      "src/main.rs",
    ],
  ));
  assert!(shallow.iter().any(|i| i == "rule-star"));
  let nested = ids(&pick(
    &vault,
    &[
      "--project-map",
      map.to_str().expect("map"),
      "--project",
      "project",
      "--language",
      "rust",
      "--path",
      "src/nested/main.rs",
    ],
  ));
  assert!(
    !nested.iter().any(|i| i == "rule-star"),
    "single star must not cross separators"
  );
  assert!(nested.iter().any(|i| i == "rule-globstar"));
  fs::remove_dir_all(&vault).ok();
  fs::remove_file(&map).ok();
}

#[test]
fn current_macro_rule_is_not_selected_for_other_projects() {
  let vault = repo_root().join("notes");
  let map = repo_root().join("build/rule-projects.json");
  let selected = pick(
    &vault,
    &[
      "--project-map",
      map.to_str().expect("map"),
      "--project",
      "other-project",
      "--language",
      "rust",
      "--path",
      "macros/tree.rs",
    ],
  );
  assert!(!ids(&selected).iter().any(|i| i == "rule-rust-prelude-macros"));
}

#[test]
fn current_macro_rule_scope_is_self_contained() {
  let vault = repo_root().join("notes");
  let map = write_map("self-contained", "{}");
  let selected = pick(
    &vault,
    &[
      "--project-map",
      map.to_str().expect("map"),
      "--project",
      "source-of-truth", // check-brand allowlist: real slug from the repo vault's own rule scope
      "--language",
      "rust",
      "--path",
      "macros/procedural/src/lib.rs",
    ],
  );
  let other = pick(
    &vault,
    &[
      "--project-map",
      map.to_str().expect("map"),
      "--project",
      "other-project",
      "--language",
      "rust",
      "--path",
      "macros/procedural/src/lib.rs",
    ],
  );
  assert!(ids(&selected).iter().any(|i| i == "rule-rust-prelude-macros"));
  assert!(!ids(&other).iter().any(|i| i == "rule-rust-prelude-macros"));
  fs::remove_file(&map).ok();
}

#[test]
fn macro_rule_is_selected_for_mapped_project() {
  let vault = repo_root().join("notes");
  let map = repo_root().join("build/rule-projects.json");
  let selected = pick(
    &vault,
    &[
      "--project-map",
      map.to_str().expect("map"),
      "--project",
      "source-of-truth", // check-brand allowlist: real slug from the repo vault's own rule scope
      "--language",
      "rust",
      "--path",
      "macros/procedural/src/lib.rs",
    ],
  );
  assert!(ids(&selected).iter().any(|i| i == "rule-rust-prelude-macros"));
}

#[test]
fn selector_rejects_symlinked_rule_files() {
  let vault = temp_vault("symlink-file");
  let outside_root = std::env::temp_dir().join(format!("select-rules-parity-outside-{}.md", std::process::id()));
  fs::write(&outside_root, "---\nid: rule-outside\ntype: rule\nlifecycle: active\nscope: {languages: [rust]}\nsummary: Test rule\n---\n\nBody.\n")
    .expect("outside");
  let linked = vault.join("public/rules/rust/linked.md");
  std::os::unix::fs::symlink(&outside_root, &linked).expect("link");
  let map = write_map("symlink-file", "{}");
  fails(
    &vault,
    &[
      "--project-map",
      map.to_str().expect("map"),
      "--project",
      "project",
      "--language",
      "rust",
    ],
    "symlinked vault entry",
  );
  fs::remove_file(&linked).ok();
  fs::remove_file(&outside_root).ok();
  fs::remove_dir_all(&vault).ok();
  fs::remove_file(&map).ok();
}

#[test]
fn selector_ignores_malformed_memory_entries() {
  let vault = temp_vault("malformed-memory");
  write_rule(&vault, "valid", "{languages: [rust]}");
  let memory = vault.join("public/memory/facts/malformed.md");
  fs::create_dir_all(memory.parent().expect("parent")).expect("memory dir");
  fs::write(&memory, "malformed non-rule content\n").expect("malformed memory");
  let map = write_map("memory", "{}");
  let selected = pick(
    &vault,
    &[
      "--project-map",
      map.to_str().expect("map"),
      "--project",
      "project",
      "--language",
      "rust",
    ],
  );
  assert_eq!(ids(&selected), ["rule-valid"]);
  fs::remove_dir_all(&vault).ok();
  fs::remove_file(&map).ok();
}

#[test]
fn selector_rejects_symlinked_rules_directory() {
  let root = std::env::temp_dir().join(format!(
    "select-rules-parity-dir-{}-{}",
    std::process::id(),
    std::time::SystemTime::now()
      .duration_since(std::time::UNIX_EPOCH)
      .expect("clock")
      .as_nanos()
  ));
  let _ = fs::remove_dir_all(&root);
  let vault = root.join("vault");
  let external = root.join("external-rules");
  fs::create_dir_all(&external).expect("external");
  fs::create_dir_all(vault.join("public")).expect("public");
  std::os::unix::fs::symlink(&external, vault.join("public/rules")).expect("link");
  let map = write_map("symlink-dir", "{}");
  fails(
    &vault,
    &[
      "--project-map",
      map.to_str().expect("map"),
      "--project",
      "project",
      "--language",
      "rust",
    ],
    "rules directory is a symlink",
  );
  fs::remove_dir_all(&root).ok();
  fs::remove_file(&map).ok();
}
