//! Port of `tests/vault-migration.sh`: verifies the documented
//! external-vault migration contract. A synthetic legacy
//! type-first vault validates as-is, then entries are reorganized
//! into the visibility-first layout with `git mv`, the template
//! link is repaired by hand, and the migrated vault validates with
//! the expected untracked files.
#[allow(dead_code)]
#[path = "suite_support/common.rs"]
mod common;

use {
  common::{
    Result,
    assert_contains,
    cargo_bin_argv,
    create_dir_all,
    finish,
    repo_root,
    run,
    run_checked,
    temp_root,
    write_text,
  },
  std::{
    fs,
    path::Path,
    process::ExitCode,
  },
};

const ENTRY_TEMPLATE: &str = "\
---\nid: __ID__\ntype: __TYPE__\ntitle: __TITLE__\ncreated: 2026-12-03\nmodified: 2026-12-03\nauthor: manual\nsource_tool: manual\nvisibility: __VISIBILITY__\nlifecycle: active\ntags: [migration, synthetic]\n---\n\nSynthetic migration fixture for __ID__.\n";

const UNSET: [&str; 2] = ["APP_VAULT_ROOT", "APP_CONFIG"];

fn s(path: &Path) -> String {
  path.to_string_lossy().into_owned()
}

fn write_entry(path: &Path, id: &str, kind: &str, title: &str, visibility: &str) -> Result<()> {
  if let Some(parent) = path.parent() {
    create_dir_all(parent)?;
  }
  let text = ENTRY_TEMPLATE
    .replace("__ID__", id)
    .replace("__TYPE__", kind)
    .replace("__TITLE__", title)
    .replace("__VISIBILITY__", visibility);
  write_text(path, &text)
}

fn git(vault: &Path, args: &[&str]) -> Result<common::Captured> {
  let mut command = vec!["git".to_owned(), "-C".to_owned(), s(vault)];
  command.extend(args.iter().map(|arg| (*arg).to_owned()));
  run(&command, &[], &UNSET)
}

fn git_checked(vault: &Path, args: &[&str], label: &str) -> Result<common::Captured> {
  let mut command = vec!["git".to_owned(), "-C".to_owned(), s(vault)];
  command.extend(args.iter().map(|arg| (*arg).to_owned()));
  run_checked(&command, &[], &UNSET, label)
}

fn assert_file_eq(left: &Path, right: &Path) -> Result<()> {
  let a = fs::read(left).unwrap_or_default();
  let b = fs::read(right).unwrap_or_default();
  if a != b {
    return Err(format!("file contents differ: {} vs {}", left.display(), right.display()).into());
  }
  Ok(())
}

fn validate_vault(root: &Path, vault: &Path) -> Result<common::Captured> {
  run(
    &cargo_bin_argv(root, "validate-vault", &["--vault-root".to_owned(), s(vault)]),
    &[],
    &UNSET,
  )
}

fn run_all() -> Result<()> {
  let root = repo_root();
  let base = temp_root("vault-migration-")?;
  let outcome = run_scenario(&root, &base);
  let _ = fs::remove_dir_all(&base);
  outcome
}

#[allow(clippy::too_many_lines)] // scenario script; steps mirror the shell original
fn run_scenario(root: &Path, base: &Path) -> Result<()> {
  let vault = base.join("external-vault");
  let original = base.join("original");
  create_dir_all(&original)?;

  write_entry(
    &vault.join("public/facts/public-fact.md"),
    "fact-public",
    "fact",
    "Public Fact",
    "public",
  )?;
  write_entry(
    &vault.join("internal/procedures/internal-procedure.md"),
    "procedure-internal",
    "procedure",
    "Internal Procedure",
    "internal",
  )?;
  write_entry(
    &vault.join("private/people/private-person.md"),
    "person-private",
    "person",
    "Private Person",
    "private",
  )?;
  write_entry(
    &vault.join("public/facts/collision.md"),
    "fact-legacy-collision",
    "fact",
    "Legacy Collision",
    "public",
  )?;
  write_entry(
    &vault.join("public/memory/facts/collision.md"),
    "fact-existing-collision",
    "fact",
    "Existing Collision",
    "public",
  )?;
  let template = vault.join("public/_templates/fact.md");
  if let Some(parent) = template.parent() {
    create_dir_all(parent)?;
  }
  write_text(
    &template,
    "---\nSynthetic public template with an unexpanded {{placeholder}}.\n",
  )?;
  let public_fact = vault.join("public/facts/public-fact.md");
  {
    let mut text = fs::read_to_string(&public_fact)?;
    text.push_str("\n[Template](../_templates/fact.md)\n");
    write_text(&public_fact, &text)?;
  }
  if !vault.join("public/facts/../_templates/fact.md").exists() {
    return Err("template link does not resolve before migration".into());
  }

  git_checked(&vault, &["init", "-q"], "vault init")?;
  git_checked(
    &vault,
    &[
      "-c",
      "user.name=Migration Test",
      "-c",
      "user.email=migration@example.invalid",
      "add",
      "public/facts/public-fact.md",
      "public/facts/collision.md",
      "public/memory/facts/collision.md",
      "internal/procedures/internal-procedure.md",
      "private/people/private-person.md",
    ],
    "vault add",
  )?;
  git_checked(
    &vault,
    &[
      "-c",
      "user.name=Migration Test",
      "-c",
      "user.email=migration@example.invalid",
      "commit",
      "-qm",
      "Create synthetic legacy vault",
    ],
    "vault commit",
  )?;

  write_entry(
    &vault.join("internal/facts/untracked-fact.md"),
    "fact-untracked",
    "fact",
    "Untracked Fact",
    "internal",
  )?;

  let copies: [(&str, &str); 7] = [
    ("public/facts/public-fact.md", "public-fact.md"),
    ("internal/procedures/internal-procedure.md", "internal-procedure.md"),
    ("private/people/private-person.md", "private-person.md"),
    ("internal/facts/untracked-fact.md", "untracked-fact.md"),
    ("public/_templates/fact.md", "fact-template.md"),
    ("public/facts/collision.md", "legacy-collision.md"),
    ("public/memory/facts/collision.md", "existing-collision.md"),
  ];
  for (from, to) in copies {
    fs::copy(vault.join(from), original.join(to))?;
  }

  // Placement is not judged: the legacy type-first layout validates.
  let legacy = validate_vault(root, &vault)?;
  if legacy.status != 0 {
    return Err(
      format!(
        "Expected the legacy type-first layout to validate (placement is not judged):\n{}\n{}",
        legacy.stdout, legacy.stderr
      )
      .into(),
    );
  }
  assert_contains(
    &format!("{}{}", legacy.stdout, legacy.stderr),
    "entries valid",
    "legacy layout validation",
  )?;

  for visibility in ["public", "internal", "private"] {
    for area in ["memory", "rules", "skills"] {
      create_dir_all(&vault.join(visibility).join(area))?;
    }
  }
  create_dir_all(&vault.join("public/memory/facts"))?;
  create_dir_all(&vault.join("internal/memory/procedures"))?;
  create_dir_all(&vault.join("private/memory/people"))?;
  create_dir_all(&vault.join("internal/memory/facts"))?;

  // The tracked destination collision must fail without side effects.
  let collision = git(
    &vault,
    &["mv", "public/facts/collision.md", "public/memory/facts/collision.md"],
  )?;
  if collision.status == 0 {
    return Err("Expected the tracked destination collision to fail".into());
  }
  assert_file_eq(
    &original.join("legacy-collision.md"),
    &vault.join("public/facts/collision.md"),
  )?;
  assert_file_eq(
    &original.join("existing-collision.md"),
    &vault.join("public/memory/facts/collision.md"),
  )?;

  git_checked(
    &vault,
    &[
      "mv",
      "public/facts/collision.md",
      "public/memory/facts/legacy-collision.md",
    ],
    "collision rename",
  )?;
  assert_file_eq(
    &original.join("legacy-collision.md"),
    &vault.join("public/memory/facts/legacy-collision.md"),
  )?;
  assert_file_eq(
    &original.join("existing-collision.md"),
    &vault.join("public/memory/facts/collision.md"),
  )?;

  git_checked(
    &vault,
    &[
      "mv",
      "public/facts/public-fact.md",
      "public/memory/facts/public-fact.md",
    ],
    "public fact move",
  )?;
  git_checked(
    &vault,
    &[
      "mv",
      "internal/procedures/internal-procedure.md",
      "internal/memory/procedures/internal-procedure.md",
    ],
    "internal procedure move",
  )?;
  git_checked(
    &vault,
    &[
      "mv",
      "private/people/private-person.md",
      "private/memory/people/private-person.md",
    ],
    "private person move",
  )?;
  fs::rename(
    vault.join("internal/facts/untracked-fact.md"),
    vault.join("internal/memory/facts/untracked-fact.md"),
  )?;

  assert_file_eq(
    &original.join("public-fact.md"),
    &vault.join("public/memory/facts/public-fact.md"),
  )?;
  if vault.join("public/memory/facts/../_templates/fact.md").exists() {
    return Err("template link unexpectedly resolves at the unmoved depth".into());
  }
  let note_path = vault.join("public/memory/facts/public-fact.md");
  let note = fs::read_to_string(&note_path)?;
  let old_link = "[Template](../_templates/fact.md)";
  let link_lines = note.lines().filter(|line| line.contains(old_link)).count();
  if link_lines != 1 {
    return Err(format!("expected exactly one template link line, found {link_lines}").into());
  }
  let repaired = note.replace(old_link, "[Template](../../_templates/fact.md)");
  write_text(&note_path, &repaired)?;
  assert_contains(
    &repaired,
    "[Template](../../_templates/fact.md)",
    "repaired template link",
  )?;
  if !vault.join("public/memory/facts/../../_templates/fact.md").exists() {
    return Err("template link does not resolve after repair".into());
  }

  assert_file_eq(
    &original.join("internal-procedure.md"),
    &vault.join("internal/memory/procedures/internal-procedure.md"),
  )?;
  assert_file_eq(
    &original.join("private-person.md"),
    &vault.join("private/memory/people/private-person.md"),
  )?;
  assert_file_eq(
    &original.join("untracked-fact.md"),
    &vault.join("internal/memory/facts/untracked-fact.md"),
  )?;
  assert_file_eq(
    &original.join("fact-template.md"),
    &vault.join("public/_templates/fact.md"),
  )?;

  let status = git_checked(
    &vault,
    &["status", "--short", "--untracked-files=all"],
    "migrated vault status",
  )?;
  assert_contains(
    &status.stdout,
    "?? internal/memory/facts/untracked-fact.md",
    "migrated vault status",
  )?;
  assert_contains(&status.stdout, "?? public/_templates/fact.md", "migrated vault status")?;

  let migrated = validate_vault(root, &vault)?;
  if migrated.status != 0 {
    return Err(
      format!(
        "migrated vault did not validate:\nstdout:\n{}\nstderr:\n{}",
        migrated.stdout, migrated.stderr
      )
      .into(),
    );
  }
  println!("external-vault migration regression: passed");
  Ok(())
}

fn main() -> ExitCode {
  finish(run_all())
}
