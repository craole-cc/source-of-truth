//! Parity ports of `tests/select_skills.py`, case for case. The Python suite
//! drove the retired `build/select-skills.py` module functions; these drive the Rust
//! `select-skills` bin (the port) plus `validate-vault` for the "both parsers"
//! cross-checks. Test names mirror the Python names one to one.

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

fn temp_vault(name: &str) -> PathBuf {
  static NEXT: AtomicUsize = AtomicUsize::new(0);
  let dir = std::env::temp_dir().join(format!(
    "select-skills-parity-{name}-{}-{}",
    std::process::id(),
    NEXT.fetch_add(1, Ordering::Relaxed)
  ));
  let _ = fs::remove_dir_all(&dir);
  fs::create_dir_all(dir.join("public/skills")).expect("create skills dir");
  dir
}

fn write_skill(
  vault: &Path,
  visibility: &str,
  name: &str,
  status: &str,
  extra: &str,
  declared_visibility: &str,
  lifecycle: &str,
) -> PathBuf {
  let entry = vault.join(visibility).join("skills").join(format!("{name}.md"));
  fs::create_dir_all(entry.parent().expect("parent")).expect("create skills");
  let tags = if extra.contains("tags:") { "" } else { "tags: []\n" };
  fs::write(
    &entry,
    format!(
      "---\nid: skill-{name}\ntype: skill\ntitle: {title}\ncreated: 2026-12-03\nmodified: 2026-12-03\nauthor: manual\nsource_tool: manual\nvisibility: {declared}\nlifecycle: {lifecycle}\nstatus: {status}\ndescription: Synthetic instructions for a test.\ntools: [gmail.read]\nagents: [codex]\nsecrets: [GMAIL_TOKEN]\nversion: 1\n{tags}{extra}---\n\nSynthetic body.\n",
      title = name.replace('-', " ").replace("skill ", "").to_uppercase().chars().take(1).collect::<String>()
        + &name.replace('-', " ").chars().skip(1).collect::<String>()
        + " Skill",
      declared = if declared_visibility.is_empty() { visibility } else { declared_visibility },
    ),
  )
  .expect("write skill");
  entry
}

fn skill(vault: &Path, visibility: &str, name: &str) -> PathBuf {
  write_skill(vault, visibility, name, "active", "", "", "active")
}

fn write_rule(vault: &Path, visibility: &str, name: &str, lifecycle: &str, extra: &str) -> PathBuf {
  let entry = vault.join(visibility).join("rules").join(format!("{name}.md"));
  fs::create_dir_all(entry.parent().expect("parent")).expect("create rules");
  fs::write(
    &entry,
    format!(
      "---\nid: rule-{name}\ntype: rule\ntitle: {title} Rule\nsummary: Synthetic rule summary for testing.\nscope:\n  languages: [rust]\n  paths: [src/]\ncreated: 2026-12-03\nmodified: 2026-12-03\nauthor: manual\nsource_tool: manual\nvisibility: {visibility}\nlifecycle: {lifecycle}\nalways: true\nenforced_by: [rustfmt, clippy]\nversion: 1\n{extra}---\n\nSynthetic rule body.\n",
      title = name.replace('-', " "),
    ),
  )
  .expect("write rule");
  entry
}

fn write_memory_entry(vault: &Path, visibility: &str, name: &str, entry_type: &str) -> PathBuf {
  let entry = vault.join(visibility).join("memory").join(format!("{name}.md"));
  fs::create_dir_all(entry.parent().expect("parent")).expect("create memory");
  fs::write(
    &entry,
    format!(
      "---\nid: {entry_type}-{name}\ntype: {entry_type}\ntitle: {name} {entry_type}\nsummary: Synthetic memory entry summary for testing.\ncreated: 2026-12-03\nmodified: 2026-12-03\nauthor: manual\nsource_tool: manual\nvisibility: {visibility}\nversion: 1\n---\n\nSynthetic memory body.\n"
    ),
  )
  .expect("write memory");
  entry
}

fn select(vault: &Path, args: &[&str]) -> Output {
  Command::new(env!("CARGO_BIN_EXE_select-skills"))
    .arg("--vault-root")
    .arg(vault)
    .args(args)
    .output()
    .expect("select-skills binary should run")
}

fn selected(vault: &Path, args: &[&str]) -> serde_json::Value {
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

fn validate_vault(vault: &Path) -> Output {
  Command::new(env!("CARGO_BIN_EXE_validate-vault"))
    .arg("--vault-root")
    .arg(vault)
    .output()
    .expect("validate-vault binary should run")
}

fn pad(entry: &Path, total: usize) {
  let mut bytes = fs::read(entry).expect("read fixture");
  while bytes.len() < total {
    bytes.push(b'x');
  }
  bytes.truncate(total);
  fs::write(entry, bytes).expect("pad fixture");
}

/// Replace the whole frontmatter line for `field`, regardless of its value.
fn set_field(entry: &Path, field: &str, value: &str) {
  use std::fmt::Write as _;
  let prefix = format!("{field}: ");
  let text = fs::read_to_string(entry).expect("read fixture");
  let mut out = String::new();
  for line in text.lines() {
    if line.starts_with(&prefix) {
      let _ = writeln!(out, "{field}: {value}");
    } else {
      out.push_str(line);
      out.push('\n');
    }
  }
  fs::write(entry, out).expect("rewrite fixture");
}

// 1 ---------------------------------------------------------------------------

#[test]
fn catalog_bounds_aggregate_active_and_inactive_source_bytes() {
  let vault = temp_vault("catalog-aggregate");
  let first = skill(&vault, "public", "alpha");
  let second = write_skill(&vault, "public", "beta", "draft", "", "", "active");
  // Under both the aggregate source limit and the output byte limit the
  // catalog holds both records, inactive included.
  pad(&first, 1_497_000);
  pad(&second, 1_498_000);
  let catalog = selected(&vault, &["--catalog"]);
  assert_eq!(catalog.as_array().expect("array").len(), 2);
  // One byte past the aggregate source limit fails closed.
  pad(&second, MAX_CATALOG_SOURCE_BYTES - 1_497_000 + 1);
  fails(&vault, &["--catalog"], "byte limit");
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn catalog_captures_inactive_source_without_selecting_it() {
  let vault = temp_vault("catalog-inactive");
  let entry = write_skill(&vault, "public", "draft", "draft", "", "", "active");
  let catalog = selected(&vault, &["--catalog"]);
  let records = catalog.as_array().expect("array");
  assert_eq!(records.len(), 1);
  assert_eq!(records[0]["active"], false);
  let source = base64_decode(records[0]["source_bytes"].as_str().expect("source"));
  assert_eq!(source, fs::read(&entry).expect("entry bytes"));
  assert_eq!(selected(&vault, &[]), serde_json::json!([]));
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn catalog_is_complete_over_listing_limit_and_validates_all_entries() {
  let vault = temp_vault("catalog-complete");
  for index in 0..55 {
    skill(&vault, "public", &format!("item-{index:03}"));
  }
  let records = selected(&vault, &["--catalog"]);
  assert_eq!(records.as_array().expect("array").len(), 55);
  assert_eq!(records[2]["source_record"]["id"], "skill-item-002");
  let broken = vault.join("public/skills/item-054.md");
  fs::write(
    &broken,
    fs::read_to_string(&broken).unwrap().replace("version: 1", "version: 0"),
  )
  .expect("break version");
  fails(&vault, &["--catalog"], "version");
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn catalog_size_limit_returns_no_partial_output() {
  let vault = temp_vault("catalog-size");
  let entry = skill(&vault, "public", "alpha");
  // Exactly at the aggregate source limit the output grows past the catalog
  // byte limit through base64: no partial output, one failure.
  pad(&entry, MAX_CATALOG_SOURCE_BYTES);
  fails(&vault, &["--catalog"], "byte limit");
  fs::remove_dir_all(&vault).ok();
}

// 5 ---------------------------------------------------------------------------

#[test]
fn unfiltered_listing_retains_duplicate_ids() {
  let vault = temp_vault("duplicate-ids");
  skill(&vault, "public", "alpha");
  let second = skill(&vault, "public", "bravo");
  fs::write(
    &second,
    fs::read_to_string(&second)
      .unwrap()
      .replace("skill-bravo", "skill-alpha"),
  )
  .expect("dup id");
  let listed = selected(&vault, &[]);
  let ids: Vec<_> = listed
    .as_array()
    .unwrap()
    .iter()
    .map(|item| item["id"].clone())
    .collect();
  assert_eq!(
    ids,
    vec![serde_json::json!("skill-alpha"), serde_json::json!("skill-alpha")]
  );
  fails(&vault, &["--id", "skill-alpha"], "multiple active");
  fails(&vault, &["--path", "public/skills/alpha.md"], "multiple active");
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn exact_id_scans_all_entries_and_rejects_duplicate_matches() {
  let vault = temp_vault("exact-scan");
  for index in 0..55 {
    skill(&vault, "public", &format!("item-{index:03}"));
  }
  let by_id = selected(&vault, &["--id", "skill-item-002"]);
  assert_eq!(by_id.as_array().unwrap().len(), 1);
  let by_path = selected(&vault, &["--path", "public/skills/item-002.md"]);
  assert_eq!(by_path.as_array().unwrap().len(), 1);
  assert_eq!(
    selected(&vault, &["--path", "public/skills/missing.md"]),
    serde_json::json!([])
  );
  fails(&vault, &[], "50");
  assert_eq!(selected(&vault, &["--id", "skill-absent"]), serde_json::json!([]));
  let unrelated = vault.join("public/skills/item-054.md");
  fs::write(
    &unrelated,
    fs::read_to_string(&unrelated)
      .unwrap()
      .replace("version: 1", "version: 0"),
  )
  .expect("break");
  fails(&vault, &["--id", "skill-item-002"], "version");
  fs::write(
    &unrelated,
    fs::read_to_string(&unrelated)
      .unwrap()
      .replace("version: 0", "version: 1")
      .replace("skill-item-054", "skill-item-002"),
  )
  .expect("restore");
  fails(&vault, &["--id", "skill-item-002"], "multiple active");
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn exact_id_rejects_invalid_identifiers_and_inactive_skills() {
  let vault = temp_vault("exact-invalid");
  write_skill(&vault, "public", "draft", "draft", "", "", "active");
  assert_eq!(selected(&vault, &["--id", "skill-draft"]), serde_json::json!([]));
  for invalid in [
    "",
    "skill-",
    "skill-X",
    "skill-a--b",
    "skill-a/../b",
    &format!("skill-{}", "a".repeat(257)),
  ] {
    let output = select(&vault, &["--id", invalid]);
    assert!(!output.status.success(), "id {invalid:?} must fail");
  }
  for invalid in [
    "public/skills/../private.md",
    "public/skills/nested/item.md",
    "public/skills/.md",
  ] {
    let output = select(&vault, &["--path", invalid]);
    assert!(!output.status.success(), "path {invalid:?} must fail");
  }
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn returns_only_sorted_active_public_summaries() {
  let vault = temp_vault("sorted");
  skill(&vault, "public", "zebra");
  write_skill(&vault, "public", "draft", "draft", "", "", "active");
  write_skill(&vault, "public", "deprecated", "deprecated", "", "", "active");
  write_skill(&vault, "public", "superseded", "active", "", "", "superseded");
  write_skill(&vault, "public", "expired", "active", "", "", "expired");
  skill(&vault, "public", "alpha");
  let bundle = vault.join("public/skills/beta-bundle");
  fs::create_dir_all(bundle.join("references")).expect("bundle dirs");
  fs::write(bundle.join("SKILL.md"), "not a standalone entry\n").expect("bundle skill");
  fs::write(bundle.join("references/index.md"), "sidecar Markdown\n").expect("sidecar");
  skill(&vault, "internal", "staff");
  skill(&vault, "private", "account");

  let value = selected(&vault, &[]);
  let items = value.as_array().expect("array");
  let ids: Vec<_> = items.iter().map(|item| item["id"].as_str().unwrap()).collect();
  assert_eq!(ids, ["skill-alpha", "skill-zebra"]);
  let paths: Vec<_> = items.iter().map(|item| item["path"].as_str().unwrap()).collect();
  assert_eq!(paths, ["public/skills/alpha.md", "public/skills/zebra.md"]);
  assert!(items[0].get("companion").is_none());
  let text = value.to_string();
  assert!(!text.contains("Synthetic body"), "bodies must not leak");
  assert!(!text.contains("beta-bundle") && !text.contains("staff") && !text.contains("account"));
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn owner_visibility_selects_only_active_skills_at_requested_level() {
  let vault = temp_vault("owner-visibility");
  skill(&vault, "public", "public-only");
  skill(&vault, "internal", "staff");
  write_skill(&vault, "internal", "draft", "draft", "", "", "active");
  skill(&vault, "private", "account");

  let internal = selected(&vault, &["--visibility", "internal"]);
  assert_eq!(internal[0]["id"], "skill-staff");
  assert_eq!(internal[0]["path"], "internal/skills/staff.md");
  let private = selected(&vault, &["--visibility", "private"]);
  assert_eq!(private[0]["id"], "skill-account");
  let by_path = selected(
    &vault,
    &["--path", "private/skills/account.md", "--visibility", "private"],
  );
  assert_eq!(by_path[0]["id"], "skill-account");
  for invalid in ["owner", "PRIVATE"] {
    let output = select(&vault, &["--visibility", invalid]);
    assert!(!output.status.success(), "visibility {invalid:?} must fail");
  }
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn active_summary_tracks_version_revisions() {
  let vault = temp_vault("versions");
  let entry = skill(&vault, "public", "versioned");
  let first = selected(&vault, &[]);
  fs::write(
    &entry,
    fs::read_to_string(&entry).unwrap().replace("version: 1", "version: 2"),
  )
  .expect("bump");
  let second = selected(&vault, &[]);
  assert_eq!(first[0]["id"], second[0]["id"]);
  assert_eq!(first[0]["path"], second[0]["path"]);
  assert_eq!(first[0]["version"], "1");
  assert_eq!(second[0]["version"], "2");
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn malformed_active_metadata_fails_closed() {
  let vault = temp_vault("bad-version");
  let entry = skill(&vault, "public", "invalid");
  fs::write(
    &entry,
    fs::read_to_string(&entry).unwrap().replace("version: 1", "version: 0"),
  )
  .expect("break");
  fails(&vault, &[], "version");
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn unknown_lifecycle_or_status_fails_closed() {
  for (field, value) in [("status", "ready"), ("lifecycle", "current")] {
    let vault = temp_vault(&format!("vocab-{field}"));
    let entry = skill(&vault, "public", "invalid");
    fs::write(
      &entry,
      fs::read_to_string(&entry)
        .unwrap()
        .replace(&format!("{field}: active"), &format!("{field}: {value}")),
    )
    .expect("break vocab");
    fails(&vault, &[], "invalid");
    fs::remove_dir_all(&vault).ok();
  }
}

#[test]
fn required_skill_lists_and_string_types_are_checked() {
  let vault = temp_vault("required-lists");
  let entry = skill(&vault, "public", "missing");
  fs::write(
    &entry,
    fs::read_to_string(&entry).unwrap().replace("tools: [gmail.read]\n", ""),
  )
  .expect("drop tools");
  fails(&vault, &[], "must be a list of strings");
  fs::remove_dir_all(&vault).ok();
}

// 14 --------------------------------------------------------------------------

#[test]
fn non_string_summary_metadata_is_rejected_by_selector_and_validator() {
  for field in ["title", "description"] {
    for value in ["0x10", "1e2", ".inf", "null", "[one, two]", "{name: value}"] {
      let vault = temp_vault("non-string");
      let entry = skill(&vault, "public", "numeric");
      set_field(&entry, field, value);
      let output = select(&vault, &[]);
      assert!(!output.status.success(), "{field}={value} must fail selection");
      assert!(
        String::from_utf8_lossy(&output.stderr).contains("YAML strings"),
        "selector message for {field}={value}"
      );
      let validated = validate_vault(&vault);
      assert!(!validated.status.success(), "{field}={value} must fail validation");
      let report = format!(
        "{}{}",
        String::from_utf8_lossy(&validated.stdout),
        String::from_utf8_lossy(&validated.stderr)
      );
      assert!(report.contains(&format!("{field}:")), "validator reports {field}");
      fs::remove_dir_all(&vault).ok();
    }
  }
}

#[test]
fn malformed_quoted_summaries_are_rejected_by_both_parsers() {
  for field in ["title", "description"] {
    for value in [
      "\"Synthetic title\" \"suffix\"",
      "'Synthetic title' 'suffix'",
      "\"Unclosed summary",
      "\"Unknown \\q escape\"",
      "\"Terminal escape\\",
      "'owner'''s method'",
      "'Check mail''",
    ] {
      let vault = temp_vault("malformed-summary");
      let entry = skill(&vault, "public", "malformed-summary");
      set_field(&entry, field, value);
      let output = select(&vault, &[]);
      assert!(!output.status.success(), "{field}={value} must fail selection");
      let validated = validate_vault(&vault);
      assert!(!validated.status.success(), "{field}={value} must fail validation");
      let report = format!(
        "{}{}",
        String::from_utf8_lossy(&validated.stdout),
        String::from_utf8_lossy(&validated.stderr)
      );
      assert!(report.contains(&format!("{field}:")), "validator reports {field}");
      fs::remove_dir_all(&vault).ok();
    }
  }
}

#[test]
fn plain_summary_may_end_with_a_quote_character() {
  let vault = temp_vault("quote-tail");
  let entry = skill(&vault, "public", "quoted-prose");
  fs::write(
    &entry,
    fs::read_to_string(&entry)
      .unwrap()
      .replace("Synthetic instructions for a test.", "Read the page called \"Inbox\""),
  )
  .expect("write prose");
  let value = selected(&vault, &[]);
  assert_eq!(value[0]["description"], "Read the page called \"Inbox\"");
  let validated = validate_vault(&vault);
  assert!(
    validated.status.success(),
    "{}",
    String::from_utf8_lossy(&validated.stdout)
  );
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn empty_quoted_skill_list_items_are_rejected_in_flow_and_block_forms() {
  for value in ["tools: [\"\"]\n", "tools:\n  - ''\n"] {
    let vault = temp_vault("empty-item");
    let entry = skill(&vault, "public", "empty-item");
    fs::write(
      &entry,
      fs::read_to_string(&entry)
        .unwrap()
        .replace("tools: [gmail.read]\n", value),
    )
    .expect("empty item");
    fails(&vault, &[], "must not be empty");
    let validated = validate_vault(&vault);
    assert!(!validated.status.success());
    fs::remove_dir_all(&vault).ok();
  }
}

#[test]
fn indented_continuation_after_inline_skill_list_is_rejected_by_both_parsers() {
  let vault = temp_vault("continued-list");
  let entry = skill(&vault, "public", "continued-list");
  fs::write(
    &entry,
    fs::read_to_string(&entry)
      .unwrap()
      .replace("tools: [gmail.read]\n", "tools: [gmail.read]\n  - browser.shell\n"),
  )
  .expect("continuation");
  fails(&vault, &[], "list has an unsupported line");
  assert!(!validate_vault(&vault).status.success());
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn yaml_hex_escapes_in_quoted_lists_match_validator() {
  let vault = temp_vault("hex-escape");
  let entry = skill(&vault, "public", "escaped");
  fs::write(
    &entry,
    fs::read_to_string(&entry)
      .unwrap()
      .replace("tools: [gmail.read]", "tools: [\"browser\\x2Eshell\"]"),
  )
  .expect("hex escape");
  let validated = validate_vault(&vault);
  assert!(
    validated.status.success(),
    "{}",
    String::from_utf8_lossy(&validated.stdout)
  );
  let value = selected(&vault, &[]);
  assert_eq!(value[0]["id"], "skill-escaped");
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn adjacent_double_quoted_list_strings_are_rejected_by_both_parsers() {
  let vault = temp_vault("adjacent-quotes");
  let entry = skill(&vault, "public", "malformed-quotes");
  fs::write(
    &entry,
    fs::read_to_string(&entry)
      .unwrap()
      .replace("tools: [gmail.read]", "tools: [\"browser\"\"shell\"]"),
  )
  .expect("adjacent strings");
  fails(&vault, &[], "invalid double-quoted string");
  let validated = validate_vault(&vault);
  assert!(!validated.status.success());
  let report = format!(
    "{}{}",
    String::from_utf8_lossy(&validated.stdout),
    String::from_utf8_lossy(&validated.stderr)
  );
  assert!(report.contains("tools: skill requires a string list"));
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn yaml_numeric_list_values_are_rejected_like_the_validator() {
  for value in ["0x10", "1e2", ".inf"] {
    let vault = temp_vault("numeric-item");
    let entry = skill(&vault, "public", "numeric");
    fs::write(
      &entry,
      fs::read_to_string(&entry)
        .unwrap()
        .replace("tools: [gmail.read]", &format!("tools: [{value}]")),
    )
    .expect("numeric item");
    fails(&vault, &[], "must be quoted");
    fs::remove_dir_all(&vault).ok();
  }
}

// 22 --------------------------------------------------------------------------

#[test]
fn tags_publications_and_optional_sample_fields_are_preserved() {
  let vault = temp_vault("optional-fields");
  write_skill(
    &vault,
    "public",
    "with-blocks",
    "active",
    "published:\n  - target: docs\n    url: https://example.invalid/skill\n    published_at: 2026-12-03T00:00:00Z\n    source_version: aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa\nsupersedes: [skill-previous]\nexpires: 2027-12-31\nconfidence: 0.9\ntags:\n  - rust\n",
    "",
    "active",
  );
  let validated = validate_vault(&vault);
  assert!(
    validated.status.success(),
    "{}",
    String::from_utf8_lossy(&validated.stdout)
  );
  let with_record = selected(&vault, &["--include-record"]);
  let record = &with_record[0]["source_record"];
  assert_eq!(record["tags"], serde_json::json!(["rust"]));
  assert_eq!(record["published"][0]["target"], "docs");
  assert_eq!(record["published"][0]["url"], "https://example.invalid/skill");
  assert_eq!(record["supersedes"], serde_json::json!(["skill-previous"]));
  assert_eq!(record["expires"], "2027-12-31");
  assert_eq!(record["confidence"], 0.9);
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn unrepresentable_published_metadata_fails_closed_for_record_delivery() {
  let vault = temp_vault("bad-published");
  write_skill(
    &vault,
    "public",
    "bad-publication",
    "active",
    "published: not-a-list\n",
    "",
    "active",
  );
  fails(&vault, &["--include-record"], "published field");
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn unknown_frontmatter_fails_closed_for_portable_record_delivery() {
  let vault = temp_vault("unknown-field");
  write_skill(
    &vault,
    "public",
    "unknown-field",
    "active",
    "custom_record_field: preserve-me\n",
    "",
    "active",
  );
  fails(&vault, &["--include-record"], "unsupported field");
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn optional_metadata_uses_the_shared_bundle_schema_validator() {
  for (field, value) in [
    ("url", "ftp:/invalid"),
    ("published_at", "yesterday"),
    ("source_version", "aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa"),
  ] {
    let vault = temp_vault("bad-publication");
    let extra = format!(
      "published:\n  - target: docs\n    url: https://example.invalid/skill\n    published_at: 2026-12-03T00:00:00Z\n    source_version: {}\n",
      "a".repeat(40)
    );
    let mut extra = extra;
    if field == "url" {
      extra = extra.replace("https://example.invalid/skill", value);
    } else if field == "published_at" {
      extra = extra.replace("2026-12-03T00:00:00Z", value);
    } else {
      extra = extra.replace(&"a".repeat(40), value);
    }
    write_skill(&vault, "public", "bad-publication", "active", &extra, "", "active");
    fails(&vault, &["--include-record"], "supported schema");
    fs::remove_dir_all(&vault).ok();
  }
  for (field, value) in [("expires", "not-a-date"), ("supersedes", "[INVALID-ID]")] {
    let vault = temp_vault("bad-optional");
    write_skill(
      &vault,
      "public",
      "bad-optional",
      "active",
      &format!("{field}: {value}\n"),
      "",
      "active",
    );
    fails(&vault, &["--include-record"], "supported schema");
    fs::remove_dir_all(&vault).ok();
  }
}

#[test]
fn visibility_must_match_the_public_skill_path() {
  let vault = temp_vault("placement");
  write_skill(&vault, "public", "mismatch", "active", "", "private", "active");
  fails(&vault, &[], "does not match public/skills placement");
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn large_skill_body_does_not_exceed_the_frontmatter_limit() {
  let vault = temp_vault("large-body");
  let entry = skill(&vault, "public", "large-body");
  let mut body = fs::read(&entry).unwrap();
  body.extend(std::iter::repeat_n(b'x', 70_000));
  fs::write(&entry, body).expect("large body");
  let value = selected(&vault, &[]);
  assert_eq!(value[0]["id"], "skill-large-body");
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn secret_like_public_summary_fails_closed() {
  let vault = temp_vault("secret-summary");
  let entry = skill(&vault, "public", "invalid");
  fs::write(
    &entry,
    fs::read_to_string(&entry)
      .unwrap()
      .replace("Synthetic instructions for a test.", &format!("ghp_{}", "x".repeat(24))),
  )
  .expect("secret summary");
  fails(&vault, &[], "secret-like");
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn symlinked_skill_path_fails_closed() {
  let vault = temp_vault("symlink");
  let outside = std::env::temp_dir().join(format!("select-skills-outside-{}.md", std::process::id()));
  fs::write(&outside, "---\nid: skill-outside\ntype: skill\n---\n").expect("outside");
  let linked = vault.join("public/skills/linked.md");
  std::os::unix::fs::symlink(&outside, &linked).expect("link");
  fails(&vault, &[], "symlink");
  fs::remove_file(&linked).ok();
  fs::remove_file(&outside).ok();
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn more_than_fifty_entries_returns_no_partial_list() {
  let vault = temp_vault("fifty-one");
  for index in 0..51 {
    skill(&vault, "public", &format!("skill-{index:02}"));
  }
  fails(&vault, &[], "50");
  fs::remove_dir_all(&vault).ok();
}

// 31 --------------------------------------------------------------------------

#[test]
fn area_rules_selects_active_rules() {
  let vault = temp_vault("area-rules");
  write_rule(&vault, "public", "check-email", "active", "");
  write_rule(&vault, "public", "format-code", "active", "");
  write_rule(&vault, "public", "draft-rule", "draft", "");
  let value = selected(&vault, &["--area", "rules"]);
  let ids: Vec<_> = value
    .as_array()
    .unwrap()
    .iter()
    .map(|item| item["id"].as_str().unwrap())
    .collect();
  assert_eq!(ids, ["rule-check-email", "rule-format-code"]);
  for rule in value.as_array().unwrap() {
    assert_eq!(rule["type"], "rule");
    assert!(rule.get("scope").is_some());
    assert_eq!(rule["path"].as_str().unwrap().split('/').nth(1), Some("rules"));
  }
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn area_rules_rejects_inactive_rules() {
  let vault = temp_vault("area-rules-inactive");
  write_rule(&vault, "public", "check-email", "active", "");
  write_rule(&vault, "public", "deprecated-rule", "superseded", "");
  let value = selected(&vault, &["--area", "rules"]);
  let ids: Vec<_> = value
    .as_array()
    .unwrap()
    .iter()
    .map(|item| item["id"].as_str().unwrap())
    .collect();
  assert_eq!(ids, ["rule-check-email"]);
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn area_memory_selects_active_entries() {
  let vault = temp_vault("area-memory");
  write_memory_entry(&vault, "public", "project-decision", "decision");
  write_memory_entry(&vault, "public", "team-preference", "preference");
  write_memory_entry(&vault, "private", "private-fact", "fact");
  let value = selected(&vault, &["--area", "memory"]);
  let ids: Vec<_> = value
    .as_array()
    .unwrap()
    .iter()
    .map(|item| item["id"].as_str().unwrap())
    .collect();
  assert_eq!(ids, ["decision-project-decision", "preference-team-preference"]);
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn area_skills_defaults_to_skills() {
  let vault = temp_vault("area-default");
  skill(&vault, "public", "check-email");
  let implicit = selected(&vault, &[]);
  let explicit = selected(&vault, &["--area", "skills"]);
  assert_eq!(implicit, explicit);
  assert_eq!(implicit.as_array().unwrap().len(), 1);
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn area_visibility_mismatch_fails() {
  let vault = temp_vault("area-visibility");
  write_rule(&vault, "private", "private-rule", "active", "");
  write_rule(&vault, "public", "public-rule", "active", "");
  let value = selected(&vault, &["--visibility", "public", "--area", "rules"]);
  let ids: Vec<_> = value
    .as_array()
    .unwrap()
    .iter()
    .map(|item| item["id"].as_str().unwrap())
    .collect();
  assert_eq!(ids, ["rule-public-rule"]);
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn area_id_filter() {
  let vault = temp_vault("area-id");
  write_rule(&vault, "public", "check-email", "active", "");
  write_rule(&vault, "public", "format-code", "active", "");
  let value = selected(&vault, &["--area", "rules", "--id", "rule-format-code"]);
  assert_eq!(value.as_array().unwrap().len(), 1);
  assert_eq!(value[0]["id"], "rule-format-code");
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn area_path_filter() {
  let vault = temp_vault("area-path");
  write_rule(&vault, "public", "check-email", "active", "");
  let value = selected(&vault, &["--area", "rules", "--path", "public/rules/check-email.md"]);
  assert_eq!(value.as_array().unwrap().len(), 1);
  assert_eq!(value[0]["id"], "rule-check-email");
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn nonexistent_area_returns_empty() {
  let vault = temp_vault("area-empty");
  skill(&vault, "public", "check-email");
  assert_eq!(selected(&vault, &["--area", "rules"]), serde_json::json!([]));
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn invalid_id_for_rules_area_rejected() {
  let vault = temp_vault("area-bad-id");
  write_rule(&vault, "public", "check-email", "active", "");
  fails(&vault, &["--area", "rules", "--id", "skill-check-email"], "rule-");
  fs::remove_dir_all(&vault).ok();
}

// 40 --------------------------------------------------------------------------

#[test]
fn version_without_id_rejected() {
  let vault = temp_vault("version-no-id");
  skill(&vault, "public", "check-email");
  let output = select(&vault, &["--version", "1"]);
  assert!(!output.status.success());
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn invalid_version_rejected() {
  let vault = temp_vault("version-invalid");
  skill(&vault, "public", "check-email");
  for bad in ["0", "01", "", "abc", "1.0"] {
    let output = select(&vault, &["--id", "skill-check-email", "--version", bad]);
    assert!(!output.status.success(), "version {bad:?} must fail");
  }
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn version_selects_matching_skill() {
  let vault = temp_vault("version-match");
  skill(&vault, "public", "check-email");
  let value = selected(&vault, &["--id", "skill-check-email", "--version", "1"]);
  assert_eq!(value.as_array().unwrap().len(), 1);
  assert_eq!(value[0]["version"], "1");
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn version_does_not_match_different_version() {
  let vault = temp_vault("version-mismatch");
  let entry = skill(&vault, "public", "check-email");
  fs::write(
    &entry,
    fs::read_to_string(&entry).unwrap().replace("version: 1", "version: 2"),
  )
  .expect("bump");
  assert_eq!(
    selected(&vault, &["--id", "skill-check-email", "--version", "1"]),
    serde_json::json!([])
  );
  let value = selected(&vault, &["--id", "skill-check-email", "--version", "2"]);
  assert_eq!(value[0]["version"], "2");
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn same_id_different_versions_without_version_filter_errors() {
  let vault = temp_vault("version-duplicate");
  skill(&vault, "public", "check-email");
  let second = vault.join("public/skills/check-email-v2.md");
  fs::write(
    &second,
    fs::read_to_string(vault.join("public/skills/check-email.md"))
      .unwrap()
      .replace("version: 1", "version: 2"),
  )
  .expect("second version");
  fails(&vault, &["--id", "skill-check-email"], "multiple active");
  fs::remove_dir_all(&vault).ok();
}

#[test]
fn version_selects_only_matching_version() {
  let vault = temp_vault("version-only");
  let entry = skill(&vault, "public", "check-email");
  fs::write(
    &entry,
    fs::read_to_string(&entry).unwrap().replace("version: 1", "version: 2"),
  )
  .expect("bump");
  let value = selected(&vault, &["--id", "skill-check-email", "--version", "2"]);
  assert_eq!(value.as_array().unwrap().len(), 1);
  assert_eq!(value[0]["version"], "2");
  fs::remove_dir_all(&vault).ok();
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
    let value = u32::try_from(position).expect("alphabet index fits u32");
    buffer = (buffer << 6) | value;
    bits += 6;
    if bits >= 8 {
      bits -= 8;
      out.push(u8::try_from((buffer >> bits) & 0xff).unwrap_or_default());
    }
  }
  out
}
