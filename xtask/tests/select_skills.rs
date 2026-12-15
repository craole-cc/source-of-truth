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

fn run(vault: &Path, extra: &[String]) -> Output {
  Command::new(env!("CARGO_BIN_EXE_select-skills"))
    .arg("--vault-root")
    .arg(vault)
    .args(extra)
    .output()
    .expect("select-skills binary should run")
}

fn temp_vault(name: &str) -> PathBuf {
  let dir = std::env::temp_dir().join(format!("sot-xtask-test-{name}-{}", std::process::id()));
  let _ = fs::remove_dir_all(&dir);
  fs::create_dir_all(dir.join("public/skills")).expect("create skills dir");
  fs::create_dir_all(dir.join("public/rules")).expect("create rules dir");
  dir
}

fn skill_frontmatter(title: &str, description: &str) -> String {
  format!(
    "---\ndescription: {description}\nid: skill-test-skill\ntype: skill\ntitle: {title}\ncreated: \"2026-01-01\"\nmodified: \"2026-01-02\"\nauthor: manual\nsource_tool: manual\nvisibility: public\nlifecycle: active\ntags: []\nversion: 1\nstatus: active\ntools: []\nagents: []\nsecrets: []\n---\n\n# Test\n"
  )
}

fn write_skill(vault: &Path, title: &str, description: &str) {
  fs::write(
    vault.join("public/skills/test-skill.md"),
    skill_frontmatter(title, description),
  )
  .expect("write skill");
}
fn stdout_json(output: &Output) -> serde_json::Value {
  assert!(
    output.status.success(),
    "stderr: {}",
    String::from_utf8_lossy(&output.stderr)
  );
  serde_json::from_slice(&output.stdout).expect("stdout should be JSON")
}

#[test]
fn selects_active_skill() {
  let vault = temp_vault("basic");
  write_skill(&vault, "Test Skill", "A test skill.");
  let output = run(&vault, &[]);
  let value = stdout_json(&output);
  let items = value.as_array().expect("array output");
  assert_eq!(items.len(), 1);
  assert_eq!(items[0]["id"], "skill-test-skill");
  assert_eq!(items[0]["title"], "Test Skill");
  assert_eq!(items[0]["path"], "public/skills/test-skill.md");
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn filters_by_id_and_version() {
  let vault = temp_vault("filter");
  write_skill(&vault, "Test Skill", "A test skill.");
  let by_id = stdout_json(&run(&vault, &["--id".to_owned(), "skill-test-skill".to_owned()]));
  assert_eq!(by_id.as_array().expect("array").len(), 1);
  let wrong_version = run(
    &vault,
    &[
      "--id".to_owned(),
      "skill-test-skill".to_owned(),
      "--version".to_owned(),
      "2".to_owned(),
    ],
  );
  assert_eq!(stdout_json(&wrong_version).as_array().expect("array").len(), 0);
  let version_without_id = run(&vault, &["--version".to_owned(), "1".to_owned()]);
  assert!(!version_without_id.status.success());
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn rejects_secret_like_title() {
  let vault = temp_vault("secret");
  write_skill(&vault, "ghp_12345678901234567890", "A test skill.");
  let output = run(&vault, &[]);
  assert!(!output.status.success());
  let stderr = String::from_utf8_lossy(&output.stderr);
  assert!(stderr.contains("secret-like"), "unexpected stderr: {stderr}");
  fs::remove_dir_all(&vault).ok();
}
#[test]
fn catalog_includes_source_bytes() {
  let vault = temp_vault("catalog");
  write_skill(&vault, "Test Skill", "A test skill.");
  let output = run(&vault, &["--catalog".to_owned()]);
  assert!(
    output.status.success(),
    "stderr: {}",
    String::from_utf8_lossy(&output.stderr)
  );
  let value: serde_json::Value = serde_json::from_slice(&output.stdout).expect("catalog JSON");
  let items = value.as_array().expect("array");
  assert_eq!(items.len(), 1);
  assert_eq!(items[0]["active"], true);
  assert!(items[0]["source_bytes"].as_str().is_some_and(|text| !text.is_empty()));
  assert_eq!(items[0]["source_record"]["id"], "skill-test-skill");
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn selects_rules_area_and_rejects_wrong_prefix() {
  let vault = temp_vault("rules");
  fs::write(
    vault.join("public/rules/test-rule.md"),
    "---\nid: rule-test-rule\ntype: rule\nvisibility: public\nlifecycle: active\nsummary: A test rule.\nversion: 1\nscope: rust\nalways: false\nenforced_by: test\n---\n\n# Rule\n",
  )
  .expect("write rule");
  let value = stdout_json(&run(&vault, &["--area".to_owned(), "rules".to_owned()]));
  let items = value.as_array().expect("array");
  assert_eq!(items.len(), 1);
  assert_eq!(items[0]["id"], "rule-test-rule");
  assert_eq!(items[0]["type"], "rule");
  let wrong = run(
    &vault,
    &[
      "--area".to_owned(),
      "skills".to_owned(),
      "--id".to_owned(),
      "rule-test-rule".to_owned(),
    ],
  );
  assert!(!wrong.status.success());
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn unfiltered_listing_preserves_duplicate_ids_but_exact_selection_rejects_them() {
  let vault = temp_vault("duplicate-ids");
  write_skill(&vault, "Alpha Skill", "A test skill.");
  let duplicate = vault.join("public/skills/duplicate.md");
  fs::write(
    &duplicate,
    skill_frontmatter("Duplicate Skill", "A second test skill.").replace("skill-test-skill", "skill-test-skill"),
  )
  .expect("write duplicate skill");

  let listed = stdout_json(&run(&vault, &[]));
  assert_eq!(
    listed
      .as_array()
      .expect("array")
      .iter()
      .filter(|item| item["id"] == "skill-test-skill")
      .count(),
    2
  );
  let exact = run(&vault, &["--id".to_owned(), "skill-test-skill".to_owned()]);
  assert!(!exact.status.success());
  assert!(String::from_utf8_lossy(&exact.stderr).contains("multiple active"));
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn exact_selection_scans_all_entries_and_catalog_is_not_limited_to_fifty() {
  let vault = temp_vault("complete-scan");
  for index in 0..55 {
    let path = vault.join(format!("public/skills/item-{index:03}.md"));
    fs::write(
      path,
      skill_frontmatter(&format!("Item {index:03}"), "A test skill.")
        .replace("skill-test-skill", &format!("skill-item-{index:03}")),
    )
    .expect("write skill");
  }
  let active = stdout_json(&run(&vault, &["--id".to_owned(), "skill-item-002".to_owned()]));
  assert_eq!(active.as_array().expect("array").len(), 1);
  let unfiltered = run(&vault, &[]);
  assert!(
    !unfiltered.status.success(),
    "listing must fail rather than return a partial list"
  );
  let catalog = stdout_json(&run(&vault, &["--catalog".to_owned()]));
  assert_eq!(catalog.as_array().expect("array").len(), 55);
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn active_skill_yaml_lists_fail_closed_on_non_strings_and_malformed_quotes() {
  let vault = temp_vault("invalid-yaml-list");
  write_skill(&vault, "Test Skill", "A test skill.");
  let path = vault.join("public/skills/test-skill.md");
  let original = fs::read_to_string(&path).expect("read fixture");
  fs::write(&path, original.replace("tags: []", "tags: [1]")).expect("write numeric list");
  assert!(!run(&vault, &[]).status.success());

  fs::write(&path, original.replace("tags: []", "tags: [\"unterminated]")).expect("write malformed quoted list");
  assert!(!run(&vault, &[]).status.success());
  fs::remove_dir_all(&vault).ok();
}
