//! Behavioral port of the former `tests/validate-vault.sh`: every fixture the
//! shell suite built, validated through `content::validate` with explicit
//! roots (no environment resolution — configuration cases live in the xtask
//! CLI tests).

use {
  content::validate::{
    self,
    Report,
  },
  std::{
    fs,
    io::Write as _,
    path::{
      Path,
      PathBuf,
    },
    process::{
      Command,
      Stdio,
    },
    sync::atomic::{
      AtomicU64,
      Ordering,
    },
  },
};

const HELPERS: &str = concat!(env!("CARGO_MANIFEST_DIR"), "/../build");

/// One temporary fixture root, unique per test.
struct Fixture {
  root: PathBuf,
}

static FIXTURE_SEQ: AtomicU64 = AtomicU64::new(0);

impl Fixture {
  fn new(name: &str) -> Self {
    let seq = FIXTURE_SEQ.fetch_add(1, Ordering::Relaxed);
    let root = std::env::temp_dir().join(format!("validate-vault-test-{}-{name}-{seq}", std::process::id()));
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(&root).expect("fixture root is created");
    Self { root }
  }

  /// The default `<root>/notes` vault, matching shell `PRJ_ROOT` fixtures.
  fn notes(&self) -> PathBuf {
    self.root.join("notes")
  }

  fn run(&self) -> Report {
    run_vault(&self.notes())
  }
}

fn run_vault(vault: &Path) -> Report {
  validate::validate(vault, Path::new(HELPERS)).expect("validation runs to completion")
}

impl Drop for Fixture {
  fn drop(&mut self) {
    let _ = fs::remove_dir_all(&self.root);
  }
}

fn write(path: &Path, body: &str) {
  if let Some(parent) = path.parent() {
    fs::create_dir_all(parent).expect("fixture directory exists");
  }
  fs::write(path, body).expect("fixture file is written");
}

/// The shell suite's `write_entry`: a complete, valid entry of one type.
fn write_entry(path: &Path, visibility: &str, entry_type: &str) {
  write(
    path,
    &format!(
      "---\nid: {entry_type}-test-entry\ntype: {entry_type}\ntitle: Test Entry\n\
       created: 2026-11-28\nmodified: 2026-11-28\nauthor: manual\nsource_tool: manual\n\
       visibility: {visibility}\nlifecycle: active\ntags: [test]\n---\n"
    ),
  );
}

/// The shell suite's `write_skill`: a complete skill with optional companion
/// and body appended after the closing delimiter.
fn write_skill(path: &Path, visibility: &str, id: &str, companion: Option<&str>, body: &str) {
  let mut text = format!(
    "---\nid: {id}\ntype: skill\ntitle: Test Skill\n\
     created: 2026-11-28\nmodified: 2026-11-28\nauthor: manual\nsource_tool: manual\n\
     visibility: {visibility}\nlifecycle: active\ntags: [test]\n\
     description: Use for synthetic validation tests.\ntools: [shell]\nagents: [codex]\n\
     secrets: [TEST_TOKEN]\nversion: 1\nstatus: active\n"
  );
  if let Some(companion) = companion {
    text.push_str("companion: ");
    text.push_str(companion);
    text.push('\n');
  }
  text.push_str("---\n");
  text.push_str(body);
  text.push('\n');
  write(path, &text);
}

/// The shell suite's `write_bundle`: a bundle directory whose `SKILL.md`
/// carries the synthetic entry record in `metadata.sot`.
fn write_bundle(vault: &Path, visibility: &str, name: &str, companion: Option<&str>) {
  let bundle = vault.join("notes").join(visibility).join("skills").join(name);
  fs::create_dir_all(&bundle).expect("bundle directory exists");
  let mut record = serde_json::json!({
    "id": format!("skill-{name}"),
    "type": "skill",
    "title": format!("{name} test skill"),
    "created": "2026-12-03",
    "modified": "2026-12-03",
    "author": "manual",
    "source_tool": "manual",
    "visibility": visibility,
    "lifecycle": "active",
    "tags": ["synthetic"],
    "version": 1,
    "status": "active",
    "tools": [],
    "agents": ["codex"],
    "secrets": [],
  });
  if let Some(companion) = companion {
    record["companion"] = serde_json::json!(companion);
  }
  // serde_json's default map is a BTreeMap: sorted keys, compact separators —
  // byte-identical to Python's sort_keys + separators.
  let encoded = serde_json::to_string(&record).expect("record serializes");
  let yaml = format!("'{}'", encoded.replace('\'', "''"));
  write(
    &bundle.join("SKILL.md"),
    &format!(
      "---\nname: {name}\ndescription: Synthetic {name} workflow for validation.\n\
       metadata:\n  sot: {yaml}\n---\n\n# Synthetic skill\n\nFollow the included reference.\n"
    ),
  );
}

/// The shell suite's `set_bundle_sot_fields`: merge updates into `metadata.sot`.
fn set_bundle_sot_fields(bundle_skill: &Path, updates: &serde_json::Value) {
  let text = fs::read_to_string(bundle_skill).expect("bundle skill is readable");
  let mut lines: Vec<String> = text.lines().map(str::to_string).collect();
  let mut replaced = false;
  for line in &mut lines {
    if let Some(rest) = line.strip_prefix("  sot: '") {
      let encoded = rest.strip_suffix('\'').expect("sot scalar is quoted");
      let decoded = encoded.replace("''", "'");
      let mut record: serde_json::Value = serde_json::from_str(&decoded).expect("sot record parses");
      record
        .as_object_mut()
        .expect("sot record is an object")
        .extend(updates.as_object().expect("updates are an object").clone());
      *line = format!(
        "  sot: '{}'",
        serde_json::to_string(&record)
          .expect("record serializes")
          .replace('\'', "''")
      );
      replaced = true;
      break;
    }
  }
  assert!(replaced, "missing metadata in test fixture");
  write(bundle_skill, &format!("{}\n", lines.join("\n")));
}

/// The shell suite's `set_skill_list`: rewrite one skill list field inline or
/// as a block.
fn set_skill_list(skill_file: &Path, field: &str, value: &str, block: bool) {
  let text = fs::read_to_string(skill_file).expect("skill file is readable");
  let prefix = format!("{field}:");
  let replaced: Vec<String> = text
    .lines()
    .map(|line| {
      if line.starts_with(&prefix) {
        if block {
          format!("{field}:\n  - {value}")
        } else {
          format!("{field}: [{value}]")
        }
      } else {
        line.to_string()
      }
    })
    .collect();
  write(skill_file, &format!("{}\n", replaced.join("\n")));
}

fn violations(report: &Report) -> String {
  report.violations.join("\n")
}

// ---------------------------------------------------------------------------
// Templates, hidden files, and public symlink refusal.
// ---------------------------------------------------------------------------

#[test]
fn template_exemption() {
  let fixture = Fixture::new("templates");
  let notes = fixture.notes();
  write(
    &notes.join("public/_templates/nested/template.md"),
    "invalid template\n",
  );
  let report = fixture.run();
  assert!(report.passed(), "templates under public/ skip: {report:?}");

  write(&notes.join("internal/_templates/entry.md"), "invalid entry\n");
  let report = fixture.run();
  let text = violations(&report);
  assert!(
    text.contains("frontmatter: file must begin with --- on the first line"),
    "internal templates validate: {text}"
  );
  assert!(text.contains("entry.md"), "path is reported: {text}");

  write(&notes.join("public/memory/_templates/entry.md"), "invalid entry\n");
  let report = fixture.run();
  let text = violations(&report);
  assert!(
    text.contains("public/memory/_templates/entry.md"),
    "nested public templates validate: {text}"
  );
}

#[test]
fn hidden_markdown_is_validated() {
  let fixture = Fixture::new("hidden");
  let notes = fixture.notes();
  write_entry(&notes.join("public/memory/.private.md"), "banana", "fact");
  let report = fixture.run();
  let text = violations(&report);
  assert!(
    text.contains("public/memory/.private.md: visibility: must be private, internal, or public"),
    "dotfile visibility fails closed: {text}"
  );

  fs::remove_file(notes.join("public/memory/.private.md")).expect("dotfile is removed");
  write_entry(&notes.join("public/memory/.meta/entry.md"), "internal", "fact");
  let report = fixture.run();
  assert!(report.passed(), "hidden flat-vault entry validates: {report:?}");
}

#[test]
fn public_symlinks_are_rejected() {
  let fixture = Fixture::new("links");
  let notes = fixture.notes();
  write_entry(&notes.join("private/memory/secret.md"), "private", "fact");
  fs::create_dir_all(notes.join("public/memory")).expect("public memory exists");
  fs::create_dir_all(notes.join("public/_templates")).expect("templates exist");
  std::os::unix::fs::symlink(
    notes.join("private/memory/secret.md"),
    notes.join("public/memory/link.md"),
  )
  .expect("file symlink is created");
  std::os::unix::fs::symlink(notes.join("private/memory"), notes.join("public/memory/linked-dir"))
    .expect("dir symlink is created");
  std::os::unix::fs::symlink(
    notes.join("private/memory/secret.md"),
    notes.join("public/_templates/link.md"),
  )
  .expect("template symlink is created");

  let report = fixture.run();
  assert!(!report.passed(), "public symlinks fail: {report:?}");
  let text = violations(&report);
  for expected in [
    "public/memory/link.md: visibility: symlinks are not allowed in public/",
    "public/memory/linked-dir: visibility: symlinks are not allowed in public/",
    "public/_templates/link.md: visibility: symlinks are not allowed in public/",
  ] {
    assert!(text.contains(expected), "expected {expected:?} in {text}");
  }
}

// ---------------------------------------------------------------------------
// Flat-vault placement: folders are organization (§2.1).
// ---------------------------------------------------------------------------

#[test]
fn matching_directory_and_legacy_ids_pass() {
  let fixture = Fixture::new("case2");
  let path = fixture.notes().join("internal/memory/facts/matching.md");
  write_entry(&path, "internal", "fact");
  let text = fs::read_to_string(&path).expect("entry is readable");
  write(&path, &text.replace("id: fact-test-entry", "id: fact-example--legacy"));
  let report = fixture.run();
  assert!(report.passed(), "legacy id passes: {report:?}");

  // Non-skill list fields accept bare scalars — the string-list contract is
  // skill-only.
  let text = fs::read_to_string(&path).expect("entry is readable");
  write(
    &path,
    &text.replace(
      "tags: [test]\n",
      "tags: [test]\ntools: [null, true, 17]\nagents:\n  - false\nsecrets: [17]\n",
    ),
  );
  let report = fixture.run();
  assert!(report.passed(), "non-skill list fields pass: {report:?}");
}

#[test]
fn public_entry_in_internal_directory_passes() {
  let fixture = Fixture::new("case3");
  write_entry(
    &fixture.notes().join("internal/memory/facts/public-in-internal.md"),
    "public",
    "fact",
  );
  let report = fixture.run();
  assert!(report.passed(), "public entry in internal/: {report:?}");
}

#[test]
fn internal_entry_in_public_directory_passes() {
  let fixture = Fixture::new("case4");
  write_entry(
    &fixture.notes().join("public/memory/facts/internal-in-public.md"),
    "internal",
    "fact",
  );
  let report = fixture.run();
  assert!(report.passed(), "internal entry in public/: {report:?}");
}

#[test]
fn private_entry_in_internal_directory_passes() {
  let fixture = Fixture::new("case5");
  write_entry(
    &fixture.notes().join("internal/memory/facts/private-in-internal.md"),
    "private",
    "fact",
  );
  let report = fixture.run();
  assert!(report.passed(), "private entry in internal/: {report:?}");
}

#[test]
fn entry_at_notes_root_passes() {
  let fixture = Fixture::new("case6");
  write(
    &fixture.notes().join("stray.md"),
    "---\nid: fact-stray\ntype: fact\ntitle: Stray Entry\n\
     created: 2026-11-28\nmodified: 2026-11-28\nauthor: manual\nsource_tool: manual\n\
     visibility: internal\nlifecycle: active\ntags: [test]\n---\n",
  );
  let report = fixture.run();
  assert!(report.passed(), "entry at notes/ root: {report:?}");
}

#[test]
fn entry_directly_under_visibility_directory_passes() {
  let fixture = Fixture::new("case7");
  write_entry(&fixture.notes().join("internal/no-type-dir.md"), "internal", "fact");
  let report = fixture.run();
  assert!(report.passed(), "entry under internal/: {report:?}");
}

#[test]
fn unknown_visibility_fails_closed() {
  let fixture = Fixture::new("unknown-visibility");
  write_entry(&fixture.notes().join("projects/example/banana.md"), "banana", "fact");
  let report = fixture.run();
  assert!(!report.passed(), "unknown visibility fails");
  let text = violations(&report);
  assert!(text.contains("banana.md"), "path is reported: {text}");
  assert!(
    text.contains("visibility: must be private, internal, or public"),
    "visibility reason: {text}"
  );
}

#[test]
fn absent_visibility_defaults_to_private() {
  let fixture = Fixture::new("absent-visibility");
  write(
    &fixture.notes().join("projects/example/default-private.md"),
    "---\nid: fact-default-private\ntype: fact\ntitle: Default Private\n\
     created: 2026-11-28\nmodified: 2026-11-28\nauthor: manual\nsource_tool: manual\n\
     lifecycle: active\ntags: [test]\n---\n",
  );
  let report = fixture.run();
  assert!(report.passed(), "absent visibility passes: {report:?}");
}

#[test]
fn dangling_private_skills_symlink_fails() {
  let fixture = Fixture::new("dangling-private-skills");
  let notes = fixture.notes();
  fs::create_dir_all(notes.join("private")).expect("private exists");
  std::os::unix::fs::symlink("missing-target", notes.join("private/skills")).expect("dangling symlink is created");
  let report = fixture.run();
  let text = violations(&report);
  assert!(
    text.contains("private/skills: skills path must be a real directory"),
    "helper rejects the dangling skills path: {text}"
  );
}

// ---------------------------------------------------------------------------
// Rule contract: scope dialect, enforced_by, summary, relocation (case9).
// ---------------------------------------------------------------------------

const VALID_RULE_FIELDS: &str = "scope: {languages: [rust], projects: [source-of-truth, example-project]}\nsummary: Prefer readable code\nalways: false\nversion: 1";

fn case9_rule_fixture(fixture: &Fixture) -> (PathBuf, String) {
  let path = fixture.notes().join("public/rules/rust/example.md");
  write_entry(&path, "public", "rule");
  let text = fs::read_to_string(&path).expect("rule is readable");
  let rule = text.replace("tags: [test]", &format!("tags: [test]\n{VALID_RULE_FIELDS}"));
  write(&path, &rule);
  let report = fixture.run();
  assert!(report.passed(), "valid rule passes: {report:?}");
  (path, rule)
}

fn rewrite_scope(rule: &Path, replacement: &str) {
  let text = fs::read_to_string(rule).expect("rule is readable");
  let replaced: Vec<String> = text
    .lines()
    .map(|line| {
      if line.starts_with("scope:") {
        replacement.to_string()
      } else {
        line.to_string()
      }
    })
    .collect();
  write(rule, &format!("{}\n", replaced.join("\n")));
}

#[test]
fn rule_scope_dialect() {
  let fixture = Fixture::new("case9");
  let (rule, valid_rule) = case9_rule_fixture(&fixture);

  for invalid_scope in [
    "scope:",
    "scope: {garbage}",
    "scope: {languages: rust}",
    "scope: {unknown: [rust]}",
    "scope: {languages: [rust],}",
    "scope: {projects: source-of-truth}",
    "scope: {projects: [SourceOfTruth]}",
  ] {
    rewrite_scope(&rule, invalid_scope);
    let report = fixture.run();
    assert!(
      !report.passed(),
      "invalid scope must fail: {invalid_scope} ({report:?})"
    );
    assert!(
      violations(&report).contains("scope: rule requires a mapping"),
      "scope reason for {invalid_scope}: {report:?}"
    );
  }

  // The block form validates lists item by item.
  rewrite_scope(
    &rule,
    "scope:\n  languages:\n    - rust\n    - nix\n  paths: [controller/engine/*]",
  );
  let report = fixture.run();
  assert!(report.passed(), "block scope passes: {report:?}");

  // A nested scalar where a list belongs fails.
  rewrite_scope(&rule, "scope:\n  languages: rust");
  let report = fixture.run();
  assert!(!report.passed(), "nested scalar scope fails");
  assert!(
    violations(&report).contains("scope: rule requires a mapping"),
    "nested scalar reason: {report:?}"
  );

  // enforced_by accepts a block list but not a bare scalar.
  let text = fs::read_to_string(&rule).expect("rule is readable");
  let with_enforced: Vec<String> = text
    .lines()
    .map(|line| {
      if line.starts_with("scope:") {
        format!("{line}\nenforced_by: clippy")
      } else {
        line.to_string()
      }
    })
    .collect();
  write(&rule, &format!("{}\n", with_enforced.join("\n")));
  let report = fixture.run();
  assert!(!report.passed(), "bare enforced_by fails");
  assert!(
    violations(&report).contains("enforced_by: must be a list of tool names"),
    "enforced_by reason: {report:?}"
  );

  // Restore the pristine rule, then drop the summary.
  let without_summary: String = valid_rule
    .lines()
    .filter(|line| !line.starts_with("summary:"))
    .collect::<Vec<_>>()
    .join("\n");
  write(&rule, &format!("{without_summary}\n"));
  let report = fixture.run();
  assert!(!report.passed(), "missing summary fails");
  assert!(
    violations(&report).contains("summary: rule requires a non-empty single-line summary"),
    "summary reason: {report:?}"
  );

  // Relocation: the flat vault accepts a rule outside rules/.
  write(&rule, &valid_rule);
  let relocated = fixture.notes().join("public/memory/example.md");
  fs::create_dir_all(relocated.parent().expect("parent exists")).expect("parent exists");
  fs::rename(&rule, &relocated).expect("rule relocates");
  let report = fixture.run();
  assert!(
    report.passed(),
    "rule outside rules/ validates (flat vault): {report:?}"
  );
}

#[test]
fn secret_pattern_in_body_fails_without_echo() {
  let fixture = Fixture::new("case10");
  let path = fixture.notes().join("internal/memory/secret.md");
  write_entry(&path, "internal", "fact");
  let text = fs::read_to_string(&path).expect("entry is readable");
  write(&path, &format!("{text}{}{}\n", "ghp_", "ABCDEFGHIJKLMNOPQRSTUVWX"));
  let report = fixture.run();
  let text = violations(&report);
  assert!(
    text.contains("secrets: possible private key or provider token"),
    "secret pattern fails: {text}"
  );
  assert!(
    !text.contains("ghp_ABCDEFGHIJKLMNOPQRSTUVWX"),
    "the match itself is never echoed: {text}"
  );
}

// ---------------------------------------------------------------------------
// Adoption backup folders at the vault root are excluded.
// ---------------------------------------------------------------------------

#[test]
fn backup_folder_exclusion() {
  let fixture = Fixture::new("backup-exclusion");
  let notes = fixture.notes();
  for dir in ["sot-backup", "sot-backup-1"] {
    fs::create_dir_all(notes.join(dir)).expect("backup dir exists");
    write(&notes.join(dir).join("note.md"), "invalid backup entry\n");
  }
  let report = fixture.run();
  assert!(report.passed(), "numbered adoption backups skip: {report:?}");

  fs::create_dir_all(notes.join("sot-backup-project")).expect("ordinary dir exists");
  write(&notes.join("sot-backup-project/note.md"), "invalid ordinary folder\n");
  let report = fixture.run();
  let text = violations(&report);
  assert!(
    text.contains("sot-backup-project/note.md"),
    "ordinary backup-like folder validates: {text}"
  );

  write(&notes.join("outside-backup.md"), "invalid entry\n");
  let report = fixture.run();
  let text = violations(&report);
  assert!(
    text.contains("outside-backup.md"),
    "files outside backups validate: {text}"
  );
}

// ---------------------------------------------------------------------------
// Skill metadata, companion disclosure, and scalar contracts.
// ---------------------------------------------------------------------------

/// The synthetic private companion body from the shell suite: two lines, used
/// for exact-body, excerpt, chunk, CRLF, and oversized disclosure cases.
const PRIVATE_BODY: &str = "This synthetic private companion body is deliberately substantial enough to exercise the exact full-body disclosure check.\nIt spans two lines so the validator tests internal newlines as well as line-ending normalization.";

#[test]
fn skill_companion_disclosure_and_metadata() {
  let fixture = Fixture::new("skills");
  let notes = fixture.notes();
  let private = notes.join("private/skills/private-companion.md");
  let public = notes.join("public/skills/public-skill.md");

  write_skill(
    &private,
    "private",
    "skill-private-companion",
    None,
    "Synthetic skill content.",
  );
  write_skill(
    &public,
    "public",
    "skill-public-example",
    Some("skill-private-companion"),
    "Synthetic skill content.",
  );
  let report = fixture.run();
  assert!(report.passed(), "valid private companion: {report:?}");

  // Exact full-body disclosure in a public skill, without echoing the body.
  write_skill(&private, "private", "skill-private-companion", None, PRIVATE_BODY);
  write_skill(
    &public,
    "public",
    "skill-public-example",
    Some("skill-private-companion"),
    &format!("Public instructions. {PRIVATE_BODY} Additional public instructions."),
  );
  let report = fixture.run();
  assert!(!report.passed(), "exact private body in public skill fails");
  let text = violations(&report);
  assert!(
    text.contains("public/skills/public-skill.md: companion: body contains a full private companion body"),
    "full-body message: {text}"
  );
  assert!(
    !text.contains(PRIVATE_BODY),
    "validator output must not include private companion text"
  );

  // A near-match (same opening, different rest) is not a copy.
  write_skill(
    &public,
    "public",
    "skill-public-example",
    Some("skill-private-companion"),
    "Public instructions. This synthetic private companion body is deliberately substantial enough to exercise an exact full-body disclosure check. Additional public instructions.",
  );
  let report = fixture.run();
  assert!(report.passed(), "near-match companion body passes: {report:?}");

  // A non-private companion target fails closed.
  write_skill(
    &notes.join("internal/skills/internal-companion.md"),
    "internal",
    "skill-internal-companion",
    None,
    "Synthetic skill content.",
  );
  write_skill(
    &notes.join("public/skills/wrong-visibility.md"),
    "public",
    "skill-wrong-visibility",
    Some("skill-internal-companion"),
    "Synthetic skill content.",
  );
  let report = fixture.run();
  let text = violations(&report);
  assert!(
    text.contains("companion: skill-internal-companion must identify a private skill"),
    "non-private companion target: {text}"
  );
  fs::remove_file(notes.join("public/skills/wrong-visibility.md")).expect("fixture file is removed");

  // A sensitive companion value must still be an id.
  write_skill(
    &notes.join("public/skills/invalid-name.md"),
    "public",
    "skill-invalid-name",
    Some("person@example.com"),
    "Synthetic skill content.",
  );
  let report = fixture.run();
  let text = violations(&report);
  assert!(
    text.contains("companion: must be the ID of a private skill"),
    "sensitive companion id: {text}"
  );
  fs::remove_file(notes.join("public/skills/invalid-name.md")).expect("fixture file is removed");

  // Missing skill fields fail individually.
  let text = fs::read_to_string(&public).expect("public skill is readable");
  let stripped: String = text
    .lines()
    .filter(|line| !line.starts_with("description:") && !line.starts_with("tools:") && !line.starts_with("status:"))
    .collect::<Vec<_>>()
    .join("\n");
  write(&public, &format!("{stripped}\n"));
  let report = fixture.run();
  let text = violations(&report);
  for expected in [
    "description: skill requires a non-empty single-line description",
    "tools: skill requires a string list",
    "status: must be draft, active, or deprecated",
  ] {
    assert!(text.contains(expected), "expected {expected:?} in {text}");
  }
}

#[test]
fn companion_excerpt_across_scan_chunk() {
  let fixture = Fixture::new("private-companion-excerpt");
  let notes = fixture.notes();
  let excerpt = &PRIVATE_BODY.as_bytes()[12..172];
  let excerpt = std::str::from_utf8(excerpt).expect("body is ASCII");
  let prefix = "P".repeat(8188);
  write_skill(
    &notes.join("private/skills/private-companion.md"),
    "private",
    "skill-private-companion",
    None,
    PRIVATE_BODY,
  );
  write_skill(
    &notes.join("public/skills/public-skill.md"),
    "public",
    "skill-public-example",
    Some("skill-private-companion"),
    &format!("{prefix}{excerpt}"),
  );
  let report = fixture.run();
  assert!(!report.passed(), "excerpt across a scan chunk fails");
  let text = violations(&report);
  assert!(
    text.contains(
      "public/skills/public-skill.md: companion: possible exact private companion excerpt of at least 160 bytes; owner review required"
    ),
    "excerpt message: {text}"
  );
  assert!(
    !text.contains(excerpt),
    "excerpt validator output must not include private text"
  );
}

#[test]
fn short_companion_excerpt_below_threshold_passes() {
  let fixture = Fixture::new("short-private-companion-excerpt");
  let notes = fixture.notes();
  let short = &PRIVATE_BODY[..159];
  write_skill(
    &notes.join("private/skills/private-companion.md"),
    "private",
    "skill-private-companion",
    None,
    PRIVATE_BODY,
  );
  write_skill(
    &notes.join("public/skills/public-skill.md"),
    "public",
    "skill-public-example",
    Some("skill-private-companion"),
    short,
  );
  let report = fixture.run();
  assert!(report.passed(), "short excerpt below threshold passes: {report:?}");
}

#[test]
fn companion_body_across_scan_chunk() {
  let fixture = Fixture::new("chunked-skill-body");
  let notes = fixture.notes();
  let prefix = "P".repeat(8192 - PRIVATE_BODY.len() / 2);
  write_skill(
    &notes.join("private/skills/private-companion.md"),
    "private",
    "skill-private-companion",
    None,
    PRIVATE_BODY,
  );
  write_skill(
    &notes.join("public/skills/public-skill.md"),
    "public",
    "skill-public-example",
    Some("skill-private-companion"),
    &format!("{prefix}{PRIVATE_BODY}"),
  );
  let report = fixture.run();
  assert!(!report.passed(), "body spanning a scan chunk fails");
  let text = violations(&report);
  assert!(
    text.contains("public/skills/public-skill.md: companion: body contains a full private companion body"),
    "chunked full-body message: {text}"
  );
  assert!(
    !text.contains(PRIVATE_BODY),
    "chunked match output must not include private companion text"
  );
}

#[test]
fn companion_body_line_ending_normalization() {
  let fixture = Fixture::new("crlf-skill-body");
  let notes = fixture.notes();
  let private = notes.join("private/skills/private-companion.md");
  write_skill(&private, "private", "skill-private-companion", None, PRIVATE_BODY);
  let crlf = fs::read(&private).expect("companion is readable");
  let crlf: Vec<u8> = crlf
    .iter()
    .flat_map(|&byte| if byte == b'\n' { vec![b'\r', b'\n'] } else { vec![byte] })
    .collect();
  fs::write(&private, crlf).expect("CRLF companion is written");
  write_skill(
    &notes.join("public/skills/public-skill.md"),
    "public",
    "skill-public-example",
    Some("skill-private-companion"),
    PRIVATE_BODY,
  );
  let report = fixture.run();
  assert!(!report.passed(), "line-ending-normalized match fails");
  assert!(
    violations(&report)
      .contains("public/skills/public-skill.md: companion: body contains a full private companion body"),
    "CRLF full-body message: {report:?}"
  );
}

#[test]
fn oversized_companion_body_fails_closed() {
  let fixture = Fixture::new("oversized-skill-body");
  let notes = fixture.notes();
  let oversized = format!("{}OVERSIZE-CANARY", "x".repeat(65_530));
  write_skill(
    &notes.join("private/skills/private-companion.md"),
    "private",
    "skill-private-companion",
    None,
    &oversized,
  );
  write_skill(
    &notes.join("public/skills/public-skill.md"),
    "public",
    "skill-public-only",
    Some("skill-private-companion"),
    "Synthetic skill content.",
  );
  let report = fixture.run();
  assert!(!report.passed(), "oversized private body fails closed");
  let text = violations(&report);
  assert!(
    text
      .contains("public/skills/public-skill.md: companion: private body exceeds the 65536-byte exact-copy check limit"),
    "oversized message: {text}"
  );
  assert!(
    !text.contains("OVERSIZE-CANARY"),
    "oversized private body text must not appear in validator output"
  );
}

#[test]
fn unresolved_companion_in_public_only_vault_passes() {
  let fixture = Fixture::new("public-only-skills");
  write_skill(
    &fixture.notes().join("public/skills/public-skill.md"),
    "public",
    "skill-public-only",
    Some("skill-private-companion"),
    "Synthetic skill content.",
  );
  let report = fixture.run();
  assert!(report.passed(), "unresolved companion in public-only vault: {report:?}");
}

#[test]
fn skill_string_list_scalar_types() {
  let fixture = Fixture::new("skill-scalars");
  let skills = fixture.notes().join("public/skills");

  let cases = [
    ("inline-null.md", "skill-inline-null", "tools", "null", false),
    ("inline-true.md", "skill-inline-true", "agents", "true", false),
    ("inline-number.md", "skill-inline-number", "secrets", "17", false),
    ("block-null.md", "skill-block-null", "tools", "null", true),
    ("block-true.md", "skill-block-true", "agents", "true", true),
    ("block-number.md", "skill-block-number", "secrets", "17", true),
  ];
  for (file, id, field, value, block) in cases {
    let path = skills.join(file);
    write_skill(&path, "public", id, None, "Synthetic skill content.");
    set_skill_list(&path, field, value, block);
  }

  let path = skills.join("quoted-scalars.md");
  write_skill(
    &path,
    "public",
    "skill-quoted-scalars",
    None,
    "Synthetic skill content.",
  );
  set_skill_list(&path, "tools", "\"null\", 'true', \"17\"", false);

  let path = skills.join("quoted-comma-inline.md");
  write_skill(
    &path,
    "public",
    "skill-quoted-comma-inline",
    None,
    "Synthetic skill content.",
  );
  set_skill_list(&path, "tools", "\"browser, shell\", \"another, tool\"", false);

  let path = skills.join("quoted-block-scalars.md");
  write_skill(
    &path,
    "public",
    "skill-quoted-block-scalars",
    None,
    "Synthetic skill content.",
  );
  set_skill_list(&path, "tools", "\"null\"", true);
  set_skill_list(&path, "agents", "'true'", true);
  set_skill_list(&path, "secrets", "\"17\"", true);

  let path = skills.join("quoted-comma-block.md");
  write_skill(
    &path,
    "public",
    "skill-quoted-comma-block",
    None,
    "Synthetic skill content.",
  );
  set_skill_list(&path, "tools", "\"browser, shell\"", true);

  write_skill(
    &skills.join("invalid-double-hyphen.md"),
    "public",
    "skill-example--legacy",
    None,
    "Synthetic skill content.",
  );

  let report = fixture.run();
  assert!(!report.passed(), "unquoted YAML scalars fail");
  let text = violations(&report);
  assert!(
    text.contains("skill requires a string list"),
    "scalar list violations present: {text}"
  );
  assert!(
    !text.contains("quoted-"),
    "quoted YAML values, including commas, remain strings: {text}"
  );
  for expected in [
    "inline-null.md: tools: skill requires a string list",
    "inline-true.md: agents: skill requires a string list",
    "inline-number.md: secrets: skill requires a string list",
    "block-null.md: tools: skill requires a string list",
    "block-true.md: agents: skill requires a string list",
    "block-number.md: secrets: skill requires a string list",
    "invalid-double-hyphen.md: id: skill IDs must use a lowercase hyphen-separated slug",
  ] {
    assert!(text.contains(expected), "expected {expected:?} in {text}");
  }
}

#[test]
fn skill_outside_skills_directory_passes() {
  let fixture = Fixture::new("flat-skill");
  write_skill(
    &fixture.notes().join("private/memory/flat-skill.md"),
    "private",
    "skill-flat-skill",
    None,
    "Synthetic skill content.",
  );
  let report = fixture.run();
  assert!(
    report.passed(),
    "skill outside skills/ validates (flat vault): {report:?}"
  );
}

// ---------------------------------------------------------------------------
// Skill bundles: records, metadata contracts, and path hardening.
// ---------------------------------------------------------------------------

#[test]
fn legacy_and_sidecar_skill_bundle_validation() {
  let fixture = Fixture::new("skill-bundles");
  let notes = fixture.notes();
  fs::create_dir_all(notes.join("public/skills")).expect("skills dir exists");
  fs::write(notes.join("public/skills/.gitkeep"), b"").expect("empty gitkeep");
  write_skill(
    &notes.join("public/skills/legacy.md"),
    "public",
    "skill-legacy",
    None,
    "Synthetic skill content.",
  );
  write_bundle(&fixture.root, "public", "review-workflow", None);
  let bundle = notes.join("public/skills/review-workflow");
  for dir in ["references", "scripts", "assets"] {
    fs::create_dir_all(bundle.join(dir)).expect("bundle subdir exists");
  }
  write(
    &bundle.join("references/guide.md"),
    "This Markdown sidecar is documentation, not a separate vault entry.\n",
  );
  write(&bundle.join("scripts/check.sh"), "#!/bin/sh\nexit 0\n");
  write(&bundle.join("assets/sample.txt"), "synthetic asset\n");

  let report = fixture.run();
  assert!(report.passed(), "bundle vault validates: {report:?}");
  assert_eq!(
    report.entry_count, 2,
    "one legacy entry plus one bundle record: {report:?}"
  );
}

#[test]
fn nonempty_skills_gitkeep_rejected() {
  let fixture = Fixture::new("nonempty-skills-gitkeep");
  fs::create_dir_all(fixture.notes().join("internal/skills")).expect("skills dir exists");
  write(&fixture.notes().join("internal/skills/.gitkeep"), "not a placeholder\n");
  let report = fixture.run();
  let text = violations(&report);
  assert!(
    text.contains("internal/skills/.gitkeep: expected a skill bundle directory"),
    "nonempty gitkeep fails: {text}"
  );
}

#[test]
fn supported_optional_bundle_fields_pass() {
  let fixture = Fixture::new("bundle-optional-metadata");
  write_bundle(&fixture.root, "public", "optional-fields", None);
  set_bundle_sot_fields(
    &fixture.notes().join("public/skills/optional-fields/SKILL.md"),
    &serde_json::json!({
      "supersedes": ["skill-older"],
      "superseded_by": "skill-newer",
      "expires": "2027-12-03",
      "confidence": 0.75,
      "published": [{
        "target": "example",
        "url": "https://example.invalid/skill",
        "published_at": "2026-12-03T00:00:00Z",
        "source_version": "0000000000000000000000000000000000000000",
      }],
    }),
  );
  let report = fixture.run();
  assert!(report.passed(), "optional fields validate: {report:?}");
  assert_eq!(report.entry_count, 1, "one bundle record: {report:?}");
}

#[test]
fn invalid_optional_bundle_metadata_rejected() {
  let invalid_records = [
    (
      r#"{"published":[{"target":"example","url":"relative/path","published_at":"2026-12-03T00:00:00Z","source_version":"0000000000000000000000000000000000000000"}]}"#,
      "metadata.sot published must contain complete publication records",
    ),
    (
      r#"{"published":[{"target":"example","url":"https://example.invalid/skill","published_at":"2026-02-30T00:00:00Z","source_version":"0000000000000000000000000000000000000000"}]}"#,
      "metadata.sot published must contain complete publication records",
    ),
    (
      r#"{"supersedes":["bad id"]}"#,
      "metadata.sot supersedes must contain valid entry IDs",
    ),
    (
      r#"{"superseded_by":"bad id"}"#,
      "metadata.sot superseded_by must be a valid entry ID",
    ),
  ];
  for (index, (record, expected)) in invalid_records.into_iter().enumerate() {
    let fixture = Fixture::new(&format!("invalid-optional-{index}"));
    write_bundle(&fixture.root, "public", "optional-fields", None);
    set_bundle_sot_fields(
      &fixture.notes().join("public/skills/optional-fields/SKILL.md"),
      &serde_json::from_str(record).expect("updates parse"),
    );
    let report = fixture.run();
    assert!(!report.passed(), "invalid optional value fails: {record}");
    assert!(
      violations(&report).contains(expected),
      "expected {expected:?} for {record}: {report:?}"
    );
  }
}

#[test]
fn private_companion_body_in_bundle_sidecar_rejected() {
  let fixture = Fixture::new("bundle-private-companion-sidecar");
  let notes = fixture.notes();
  write_skill(
    &notes.join("private/skills/private-companion.md"),
    "private",
    "skill-private-companion",
    None,
    PRIVATE_BODY,
  );
  write_bundle(
    &fixture.root,
    "public",
    "public-bundle",
    Some("skill-private-companion"),
  );
  let sidecar = notes.join("public/skills/public-bundle/references");
  fs::create_dir_all(&sidecar).expect("references exists");
  write(&sidecar.join("guide.md"), &format!("{PRIVATE_BODY}\n"));

  let report = fixture.run();
  assert!(!report.passed(), "private companion body in sidecar fails");
  let text = violations(&report);
  assert!(
    text.contains("public/skills/public-bundle/SKILL.md: companion: body contains a full private companion body"),
    "sidecar full-body message: {text}"
  );
  assert!(
    !text.contains(PRIVATE_BODY),
    "bundle companion output must not contain private body text"
  );
}

#[test]
fn private_companion_excerpt_in_bundle_sidecar_requires_review() {
  let fixture = Fixture::new("bundle-private-companion-sidecar-excerpt");
  let notes = fixture.notes();
  let excerpt = &PRIVATE_BODY.as_bytes()[12..172];
  let excerpt = std::str::from_utf8(excerpt).expect("body is ASCII");
  write_skill(
    &notes.join("private/skills/private-companion.md"),
    "private",
    "skill-private-companion",
    None,
    PRIVATE_BODY,
  );
  write_bundle(
    &fixture.root,
    "public",
    "public-bundle",
    Some("skill-private-companion"),
  );
  let sidecar = notes.join("public/skills/public-bundle/references");
  fs::create_dir_all(&sidecar).expect("references exists");
  write(
    &sidecar.join("guide.md"),
    &format!("Public guide begins. {excerpt} Public guide ends.\n"),
  );

  let report = fixture.run();
  assert!(!report.passed(), "sidecar excerpt requires review");
  let text = violations(&report);
  assert!(
    text.contains(
      "public/skills/public-bundle/SKILL.md: companion: possible exact private companion excerpt of at least 160 bytes; owner review required"
    ),
    "sidecar excerpt message: {text}"
  );
  assert!(
    !text.contains(excerpt),
    "bundle excerpt diagnostic must not include private text"
  );
}

#[test]
fn bundle_frontmatter_rejections() {
  // Name mismatch.
  let fixture = Fixture::new("bundle-name-mismatch");
  write_bundle(&fixture.root, "public", "review-workflow", None);
  let skill = fixture.notes().join("public/skills/review-workflow/SKILL.md");
  let text = fs::read_to_string(&skill).expect("bundle skill is readable");
  write(&skill, &text.replace("name: review-workflow", "name: different-name"));
  let report = fixture.run();
  assert!(
    violations(&report).contains("SKILL.md name must match its directory"),
    "name mismatch fails: {report:?}"
  );

  // Missing root SKILL.md.
  let fixture = Fixture::new("bundle-missing-skill");
  write_bundle(&fixture.root, "public", "review-workflow", None);
  fs::remove_file(fixture.notes().join("public/skills/review-workflow/SKILL.md")).expect("bundle skill is removed");
  let report = fixture.run();
  assert!(
    violations(&report).contains("bundle requires one root SKILL.md"),
    "missing SKILL.md fails: {report:?}"
  );

  // metadata must contain only the sot field.
  let fixture = Fixture::new("bundle-metadata-only-sot");
  write_bundle(&fixture.root, "public", "review-workflow", None);
  let skill = fixture.notes().join("public/skills/review-workflow/SKILL.md");
  let text = fs::read_to_string(&skill).expect("bundle skill is readable");
  write(&skill, &text.replace("  sot:", "  other:"));
  let report = fixture.run();
  assert!(
    violations(&report).contains("metadata must contain only the sot field"),
    "non-sot metadata fails: {report:?}"
  );
}

#[test]
fn bundle_name_collision_with_standalone_skill() {
  let fixture = Fixture::new("bundle-name-collision");
  write_skill(
    &fixture.notes().join("public/skills/review-workflow.md"),
    "public",
    "skill-review-workflow",
    None,
    "Synthetic skill content.",
  );
  write_bundle(&fixture.root, "public", "review-workflow", None);
  let report = fixture.run();
  assert!(
    violations(&report).contains("name collides with a standalone skill"),
    "bundle/standalone collision fails: {report:?}"
  );
}

#[test]
fn bundle_symlink_rejected() {
  let fixture = Fixture::new("bundle-symlink");
  write_bundle(&fixture.root, "public", "safe-bundle", None);
  std::os::unix::fs::symlink(
    "/etc/passwd",
    fixture.notes().join("public/skills/safe-bundle/references-link"),
  )
  .expect("bundle symlink is created");
  let report = fixture.run();
  assert!(
    violations(&report).contains("bundle contains a symlink"),
    "bundle symlink fails: {report:?}"
  );
}

#[test]
fn bundle_encoded_traversal_rejected() {
  let fixture = Fixture::new("bundle-unsafe-path");
  write_bundle(&fixture.root, "public", "safe-bundle", None);
  fs::create_dir_all(fixture.notes().join("public/skills/safe-bundle/%2e%2e")).expect("encoded dir exists");
  let report = fixture.run();
  assert!(
    violations(&report).contains("encoded separator or dot segment"),
    "encoded dot segment fails: {report:?}"
  );
}

#[test]
fn bundle_control_path_rejected() {
  let fixture = Fixture::new("bundle-control-path");
  write_bundle(&fixture.root, "public", "safe-bundle", None);
  write(
    &fixture.notes().join("public/skills/safe-bundle").join("bad\nname"),
    "invalid path",
  );
  let report = fixture.run();
  assert!(
    violations(&report).contains("bundle path contains an unsafe component"),
    "control character path fails: {report:?}"
  );
}

#[test]
fn bundle_unicode_control_path_rejected() {
  let fixture = Fixture::new("bundle-unicode-control");
  write_bundle(&fixture.root, "public", "safe-bundle", None);
  write(
    &fixture
      .notes()
      .join("public/skills/safe-bundle")
      .join("unsafe\u{202e}-name"),
    "synthetic",
  );
  let report = fixture.run();
  assert!(
    violations(&report).contains("bundle path contains an unsafe component"),
    "unicode control path fails: {report:?}"
  );
}

#[test]
fn bundle_noncanonical_encoded_paths_rejected() {
  // Percent-encoded duplicate of an existing name.
  let fixture = Fixture::new("bundle-duplicate-path");
  write_bundle(&fixture.root, "public", "safe-bundle", None);
  let bundle = fixture.notes().join("public/skills/safe-bundle");
  write(&bundle.join("asset"), "first\n");
  write(&bundle.join("%61sset"), "second\n");
  let report = fixture.run();
  assert!(
    violations(&report).contains("not canonical NFC text without percent escapes"),
    "noncanonical encoded path fails: {report:?}"
  );

  // Nested encoded directory collision.
  let fixture = Fixture::new("bundle-nested-collision");
  write_bundle(&fixture.root, "public", "safe-bundle", None);
  let bundle = fixture.notes().join("public/skills/safe-bundle");
  write(&bundle.join("references/guide.md"), "first\n");
  write(&bundle.join("%72eferences/guide.md"), "second\n");
  let report = fixture.run();
  assert!(
    violations(&report).contains("not canonical NFC text without percent escapes"),
    "nested encoded collision fails: {report:?}"
  );

  // Unicode normalization collision (NFC vs NFD).
  let fixture = Fixture::new("bundle-unicode-collision");
  write_bundle(&fixture.root, "public", "safe-bundle", None);
  let bundle = fixture.notes().join("public/skills/safe-bundle");
  for name in ["caf\u{e9}", "cafe\u{301}"] {
    write(&bundle.join("references").join(name).join("guide.md"), "synthetic");
  }
  let report = fixture.run();
  assert!(
    violations(&report).contains("not canonical NFC text without percent escapes"),
    "unicode normalization collision fails: {report:?}"
  );
}

#[test]
fn bundle_open_race_rejected_without_blocking() {
  let fixture = Fixture::new("bundle-open-race");
  write_bundle(&fixture.root, "public", "safe-bundle", None);
  let bundle = fixture.notes().join("public/skills/safe-bundle");
  write(&bundle.join("race"), "regular before race\n");

  let script = r#"
import importlib.util
import os
from pathlib import Path
import sys
import time

helper, bundle = Path(sys.argv[1]), Path(sys.argv[2])
spec = importlib.util.spec_from_file_location("bundle_validator", helper)
module = importlib.util.module_from_spec(spec)
assert spec.loader is not None
spec.loader.exec_module(module)
root_fd = os.open(bundle, os.O_RDONLY | os.O_DIRECTORY)
real_stat = os.stat
swapped = False

def swap_after_stat(path, *args, **kwargs):
    global swapped
    result = real_stat(path, *args, **kwargs)
    if path == "race" and not swapped:
        os.unlink(path, dir_fd=kwargs["dir_fd"])
        os.mkfifo(path, dir_fd=kwargs["dir_fd"])
        swapped = True
    return result

try:
    os.stat = swap_after_stat
    try:
        module.list_bundle(root_fd, time.monotonic())
    except module.BundleError:
        if not swapped:
            raise
    else:
        raise SystemExit("race replacement was not rejected")
finally:
    os.stat = real_stat
    os.close(root_fd)
"#;
  let mut child = Command::new("timeout")
    .arg("5")
    .arg("python3")
    .arg("-")
    .arg(HELPERS.to_string() + "/validate-skill-bundles.py")
    .arg(&bundle)
    .stdin(Stdio::piped())
    .stdout(Stdio::null())
    .stderr(Stdio::null())
    .spawn()
    .expect("race harness starts");
  child
    .stdin
    .take()
    .expect("stdin is piped")
    .write_all(script.as_bytes())
    .expect("script is written");
  let status = child.wait().expect("race harness finishes");
  assert!(status.success(), "regular-file to FIFO race fails safely");
}

#[test]
fn bundle_path_depth_limit() {
  let fixture = Fixture::new("bundle-path-depth");
  write_bundle(&fixture.root, "public", "safe-bundle", None);
  let mut deep = fixture.notes().join("public/skills/safe-bundle");
  for index in 1..=16 {
    deep = deep.join(format!("d{index}"));
    fs::create_dir_all(&deep).expect("deep dir exists");
  }
  write(&deep.join("leaf.txt"), "leaf\n");
  let report = fixture.run();
  assert!(
    violations(&report).contains("bundle path exceeds the 16-component limit"),
    "depth limit fails: {report:?}"
  );
}

#[test]
fn bundle_special_file_rejected() {
  let fixture = Fixture::new("bundle-special-file");
  write_bundle(&fixture.root, "public", "safe-bundle", None);
  let status = Command::new("mkfifo")
    .arg(fixture.notes().join("public/skills/safe-bundle/pipe"))
    .status()
    .expect("mkfifo runs");
  assert!(status.success(), "fifo is created");
  let report = fixture.run();
  assert!(
    violations(&report).contains("bundle contains a non-regular file"),
    "non-regular file fails: {report:?}"
  );
}

#[test]
fn bundle_nested_skill_rejected() {
  let fixture = Fixture::new("bundle-nested-skill");
  write_bundle(&fixture.root, "public", "safe-bundle", None);
  let bundle = fixture.notes().join("public/skills/safe-bundle");
  fs::create_dir_all(bundle.join("nested")).expect("nested dir exists");
  fs::copy(bundle.join("SKILL.md"), bundle.join("nested/SKILL.md")).expect("nested skill is copied");
  let report = fixture.run();
  assert!(
    violations(&report).contains("nested SKILL.md files are not supported"),
    "nested SKILL.md fails: {report:?}"
  );
}

#[test]
fn bundle_sidecar_secret_scan() {
  let fixture = Fixture::new("bundle-secret-sidecar");
  write_bundle(&fixture.root, "public", "secret-check", None);
  let references = fixture.notes().join("public/skills/secret-check/references");
  fs::create_dir_all(&references).expect("references exists");
  let credential = format!("synthetic credential: ghp_{}", "ABCDEFGHIJKLMNOPQRSTUVWX");
  write(&references.join("guide.md"), &format!("{credential}\n"));
  let report = fixture.run();
  let text = violations(&report);
  assert!(
    text.contains("references/guide.md: possible private key or provider token"),
    "sidecar secret scan: {text}"
  );
  assert!(
    !text.contains("ghp_ABCDEFGHIJKLMNOPQRSTUVWX"),
    "bundle diagnostics must not include credential-like text: {text}"
  );
}

#[test]
fn bundle_file_count_limit() {
  let fixture = Fixture::new("bundle-limits");
  write_bundle(&fixture.root, "public", "too-many", None);
  let bundle = fixture.notes().join("public/skills/too-many");
  for index in 1..=512 {
    write(&bundle.join(format!("file-{index}")), "");
  }
  let report = fixture.run();
  assert!(
    violations(&report).contains("bundle exceeds the 512-file limit"),
    "file count limit fails: {report:?}"
  );
}

#[test]
fn bundle_size_limit() {
  let fixture = Fixture::new("bundle-bytes");
  write_bundle(&fixture.root, "public", "too-large", None);
  let large = fixture.notes().join("public/skills/too-large/large.bin");
  let file = fs::File::create(&large).expect("large file is created");
  file.set_len(16_777_217).expect("file exceeds 16 MiB");
  let report = fixture.run();
  assert!(
    violations(&report).contains("bundle exceeds the 16 MiB size limit"),
    "size limit fails: {report:?}"
  );
}
