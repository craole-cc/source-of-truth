//! Port of `tests/vault-commit.sh`: exercises the vault-commit
//! helper in an isolated temporary Git repository with a copied
//! `validate-vault` binary — dry-run reformatting, formatter
//! safety, move/delete warnings, `--include-moves` staging,
//! cross-boundary and template-move rejection, and external/config
//! vault selection. The helper under test is still shell (converted
//! in the build-commands wave); this harness is Rust.
#[allow(dead_code)]
#[path = "suite_support/common.rs"]
mod common;

use {
  common::{
    Captured,
    Result,
    append_text,
    assert_contains,
    create_dir_all,
    finish,
    repo_root,
    run_checked,
    run_checked_in_dir,
    run_in_dir,
    temp_root,
    write_text,
  },
  std::{
    fs,
    os::unix::fs::PermissionsExt,
    path::Path,
    process::ExitCode,
  },
};

const NOTE: &str = "\
---\nid: fact-vault-test\ntype: fact\ntitle: Vault test\ncreated: 2020-01-01\nmodified: 2020-01-01\nauthor: manual\nsource_tool: manual\nvisibility: public\nlifecycle: draft\ntags: []\n---\n\nOriginal.\n";

fn s(path: &Path) -> String {
  path.to_string_lossy().into_owned()
}

fn git(repo: &Path, args: &[&str]) -> Result<Captured> {
  let mut command = vec!["git".to_owned()];
  command.extend(args.iter().map(|arg| (*arg).to_owned()));
  run_in_dir(&command, repo, &[], &[])
}

fn git_checked(repo: &Path, args: &[&str], label: &str) -> Result<Captured> {
  let mut command = vec!["git".to_owned()];
  command.extend(args.iter().map(|arg| (*arg).to_owned()));
  run_checked_in_dir(&command, repo, &[], &[], label)
}

fn head_is(repo: &Path, expected: &str) -> Result<()> {
  let current = git_checked(repo, &["rev-parse", "HEAD"], "git rev-parse HEAD")?;
  if current.stdout.trim_end_matches('\n') != expected {
    return Err(format!("expected HEAD {expected}, found {}", current.stdout.trim()).into());
  }
  Ok(())
}

fn head(repo: &Path) -> Result<String> {
  let captured = git_checked(repo, &["rev-parse", "HEAD"], "git rev-parse HEAD")?;
  Ok(captured.stdout.trim_end_matches('\n').to_owned())
}

fn status_z(repo: &Path, pathspec: &str) -> Result<String> {
  let captured = git_checked(repo, &["status", "--porcelain=v1", "-z", "--", pathspec], "git status")?;
  Ok(captured.stdout)
}

fn lines_equal(sorted_a: &[String], sorted_b: &[String]) -> bool {
  sorted_a == sorted_b
}

fn sorted_lines(lines: &[String]) -> Vec<String> {
  let mut sorted = lines.to_vec();
  sorted.sort();
  sorted
}

/// awk section extraction between a start-line predicate and an
/// end-line predicate (start exclusive, end exclusive).
fn section_lines<F: Fn(&str) -> bool, G: Fn(&str) -> bool>(text: &str, is_start: F, is_end: G) -> Vec<String> {
  let mut section = false;
  let mut out = Vec::new();
  for line in text.lines() {
    if !section {
      if is_start(line) {
        section = true;
      }
      continue;
    }
    if is_end(line) {
      break;
    }
    out.push(line.to_owned());
  }
  out
}

fn has_exact_line(text: &str, expected: &str) -> bool {
  text.lines().any(|line| line == expected)
}

fn file_has_line(path: &Path, expected: &str) -> bool {
  let text = fs::read_to_string(path).unwrap_or_default();
  has_exact_line(&text, expected)
}

fn assert_staged(repo: &Path, pathspec: &str) -> Result<()> {
  let captured = git(repo, &["diff", "--cached", "--quiet", "--", pathspec])?;
  if captured.status == 0 {
    return Err(format!("expected {pathspec} to remain staged").into());
  }
  Ok(())
}

fn assert_in_head(repo: &Path, object: &str) -> Result<()> {
  let captured = git(repo, &["cat-file", "-e", object])?;
  if captured.status != 0 {
    return Err(format!("expected {object} in HEAD, cat-file failed: {}", captured.stderr).into());
  }
  Ok(())
}

fn assert_not_in_head(repo: &Path, object: &str) -> Result<()> {
  let captured = git(repo, &["cat-file", "-e", object])?;
  if captured.status == 0 {
    return Err(format!("expected {object} NOT in HEAD").into());
  }
  Ok(())
}

fn show_head_contains(repo: &Path, object: &str, needle: &str) -> Result<()> {
  let captured = git_checked(repo, &["show", object], "git show")?;
  assert_contains(&captured.stdout, needle, &format!("git show {object}"))
}

fn files_equal(left: &Path, right: &Path) -> Result<()> {
  let a = fs::read(left).unwrap_or_default();
  let b = fs::read(right).unwrap_or_default();
  if a != b {
    return Err(format!("file contents differ: {} vs {}", left.display(), right.display()).into());
  }
  Ok(())
}

struct Ctx<'a> {
  repo: &'a Path,
  script: &'a Path,
}

impl Ctx<'_> {
  fn vault_commit(&self, args: &[&str], envs: &[(&str, &str)]) -> Result<Captured> {
    let mut command = vec![s(self.script)];
    command.extend(args.iter().map(|arg| (*arg).to_owned()));
    run_in_dir(&command, self.repo, envs, &["APP_VAULT_ROOT", "APP_CONFIG"])
  }

  fn vault_commit_checked(&self, args: &[&str], envs: &[(&str, &str)], label: &str) -> Result<Captured> {
    let mut command = vec![s(self.script)];
    command.extend(args.iter().map(|arg| (*arg).to_owned()));
    run_checked_in_dir(&command, self.repo, envs, &["APP_VAULT_ROOT", "APP_CONFIG"], label)
  }
}

fn combined(captured: &Captured) -> String {
  format!("{}{}", captured.stdout, captured.stderr)
}

fn run_all() -> Result<()> {
  let root = repo_root();
  let repo = temp_root("vault-commit-suite-")?;
  let outcome = run_scenario(&root, &repo);
  let _ = fs::remove_dir_all(&repo);
  outcome
}

#[allow(clippy::too_many_lines)] // scenario script; steps mirror the shell original
fn run_scenario(source_root: &Path, repo: &Path) -> Result<()> {
  let today_captured = run_checked(&["date".to_owned(), "+%F".to_owned()], &[], &[], "date")?;
  let today = today_captured.stdout.trim().to_owned();

  run_checked(
    &[
      "cargo".to_owned(),
      "build".to_owned(),
      "--quiet".to_owned(),
      "--locked".to_owned(),
      "--manifest-path".to_owned(),
      s(&source_root.join("Cargo.toml")),
      "-p".to_owned(),
      "xtask".to_owned(),
      "--bin".to_owned(),
      "validate-vault".to_owned(),
    ],
    &[],
    &[],
    "validate-vault build",
  )?;
  let target_dir = std::env::var("CARGO_TARGET_DIR")
    .ok()
    .filter(|value| !value.is_empty())
    .map_or_else(|| source_root.join("target"), std::path::PathBuf::from);
  let vault_bin = target_dir.join("debug").join("validate-vault");

  create_dir_all(&repo.join("build"))?;
  create_dir_all(&repo.join("notes/public/memory"))?;
  fs::copy(&vault_bin, repo.join("build/validate-vault"))?;
  fs::copy(
    source_root.join("build/vault-commit.sh"),
    repo.join("build/vault-commit.sh"),
  )?;
  fs::copy(source_root.join(".rumdl.toml"), repo.join(".rumdl.toml"))?;

  git_checked(repo, &["init", "-q"], "git init")?;
  git_checked(repo, &["config", "user.name", "Vault test"], "git config name")?;
  git_checked(
    repo,
    &["config", "user.email", "vault-test@example.invalid"],
    "git config email",
  )?;

  let memory = repo.join("notes/public/memory");
  let note = memory.join("note.md");
  let independent = memory.join("independent.md");
  let decision = memory.join("Decision Test.md");
  write_text(&note, NOTE)?;
  write_text(&independent, &NOTE.replacen("fact-vault-test", "fact-independent", 1))?;
  write_text(&repo.join("unrelated.txt"), "before\n")?;
  git_checked(repo, &["add", "."], "git add initial")?;
  git_checked(repo, &["commit", "-qm", "Initial test state"], "git commit initial")?;

  append_text(&note, "changed   \n\n| Item | Value |\n| --- | --- |\n| A | B |\n")?;
  let note_text = fs::read_to_string(&note)?;
  write_text(
    &decision,
    &note_text.replacen("fact-vault-test", "fact-vault-test-new", 1),
  )?;
  append_text(&repo.join("unrelated.txt"), "unrelated staged\n")?;
  git_checked(repo, &["add", "unrelated.txt"], "git add unrelated")?;
  let before = head(repo)?;

  let ctx = Ctx {
    repo,
    script: &repo.join("build/vault-commit.sh"),
  };
  let repo_value = s(repo);
  let prj = [("PRJ_ROOT", repo_value.as_str())];

  // Dry run: would-reformat report, no commit, no date rewrite.
  let dry = ctx.vault_commit_checked(&["--dry-run"], &prj, "vault-commit --dry-run")?;
  assert_contains(
    &dry.stdout,
    "vault-commit: would reformat notes/public/memory/Decision Test.md",
    "dry-run output",
  )?;
  if !file_has_line(&decision, "changed   ") {
    return Err("dry run unexpectedly reformatted Decision Test.md".into());
  }
  head_is(repo, &before)?;
  if !file_has_line(&note, "modified: 2020-01-01") {
    return Err("dry run unexpectedly updated the modified date".into());
  }

  // A formatter making non-whitespace changes is rejected.
  let fake_bin = repo.join("fake-bin");
  create_dir_all(&fake_bin)?;
  let fake_rumdl = fake_bin.join("rumdl");
  write_text(&fake_rumdl, "#!/bin/sh\nprintf '\\nUnexpected content\\n' >>\"$4\"\n")?;
  fs::set_permissions(&fake_rumdl, fs::Permissions::from_mode(0o755))?;
  let inherited_path = std::env::var("PATH").unwrap_or_default();
  let fake_path = format!("{}:{inherited_path}", s(&fake_bin));
  let unsafe_envs = [("PRJ_ROOT", repo_value.as_str()), ("PATH", fake_path.as_str())];
  let unsafe_run = ctx.vault_commit(&[], &unsafe_envs)?;
  if unsafe_run.status == 0 {
    return Err("Expected non-whitespace formatter changes to be rejected".into());
  }
  assert_contains(
    &combined(&unsafe_run),
    "rumdl would change content beyond whitespace or table alignment",
    "unsafe formatter output",
  )?;
  head_is(repo, &before)?;
  if !file_has_line(&decision, "changed   ") {
    return Err("unsafe formatter run modified Decision Test.md".into());
  }

  // Normal run commits the reformatted notes and dates.
  ctx.vault_commit_checked(&[], &prj, "vault-commit")?;
  show_head_contains(repo, "HEAD:notes/public/memory/note.md", &format!("modified: {today}"))?;
  assert_in_head(repo, "HEAD:notes/public/memory/Decision Test.md")?;
  {
    let shown = git_checked(
      repo,
      &["show", "HEAD:notes/public/memory/Decision Test.md"],
      "git show Decision",
    )?;
    if !has_exact_line(&shown.stdout, "changed") {
      return Err("committed Decision Test.md is missing the trimmed changed line".into());
    }
  }
  let committed_unrelated = git_checked(repo, &["show", "HEAD:unrelated.txt"], "git show unrelated")?;
  if committed_unrelated.stdout.trim_end_matches('\n') != "before" {
    return Err("unrelated.txt was unexpectedly committed with staged content".into());
  }
  assert_staged(repo, "unrelated.txt")?;

  // Deleted/renamed notes block the plain run in both modes.
  let renamed = memory.join("Renamed Note.md");
  let new_note = memory.join("New Note.md");
  git_checked(
    repo,
    &[
      "mv",
      "notes/public/memory/Decision Test.md",
      "notes/public/memory/Renamed Note.md",
    ],
    "git mv Decision",
  )?;
  fs::remove_file(&note)?;
  {
    let text = fs::read_to_string(&renamed)?;
    write_text(
      &new_note,
      &text.replacen("fact-vault-test-new", "fact-vault-test-untracked", 1),
    )?;
  }
  let status_before = status_z(repo, "notes/public")?;
  let before = head(repo)?;
  for mode in ["--dry-run", "normal"] {
    let args: &[&str] = if mode == "--dry-run" { &["--dry-run"] } else { &[] };
    let output = ctx.vault_commit_checked(args, &prj, "vault-commit with deletions")?;
    let text = &output.stdout;
    assert_contains(
      text,
      "not committed: deleted/renamed, handle manually:",
      "warning output",
    )?;
    if !has_exact_line(text, "re-run with --include-moves to commit these") {
      return Err("warning output is missing the --include-moves hint line".into());
    }
    for path in [
      "notes/public/memory/Decision Test.md",
      "notes/public/memory/Renamed Note.md",
      "notes/public/memory/note.md",
    ] {
      assert_contains(text, path, "warning output paths")?;
    }
    assert_contains(
      text,
      "skipping untracked note while deletions or renames exist: notes/public/memory/New Note.md",
      "warning output untracked",
    )?;
    let status_after = status_z(repo, "notes/public")?;
    if status_after != status_before {
      return Err("vault-commit changed the index/worktree status in deletion mode".into());
    }
    head_is(repo, &before)?;
  }

  // An independent change still commits alongside the warning.
  append_text(&independent, "\nIndependent change.\n")?;
  let independent_output = ctx.vault_commit_checked(&[], &prj, "vault-commit independent")?;
  assert_contains(
    &independent_output.stdout,
    "not committed: deleted/renamed, handle manually:",
    "independent output",
  )?;
  if status_z(repo, "notes/public")? != status_before {
    return Err("independent commit changed the expected remaining status".into());
  }
  show_head_contains(repo, "HEAD:notes/public/memory/independent.md", "Independent change.")?;

  // Unstaged rename: same warning shape, nothing committed.
  git_checked(repo, &["reset", "--hard", "-q", "HEAD"], "git reset hard")?;
  fs::remove_file(&new_note)?;
  let unstaged_rename = memory.join("Unstaged Rename.md");
  fs::rename(&decision, &unstaged_rename)?;
  let status_before = status_z(repo, "notes/public")?;
  let before = head(repo)?;
  let unstaged_output = ctx.vault_commit_checked(&[], &prj, "vault-commit unstaged rename")?;
  assert_contains(
    &unstaged_output.stdout,
    "notes/public/memory/Decision Test.md",
    "unstaged output",
  )?;
  assert_contains(
    &unstaged_output.stdout,
    "skipping untracked note while deletions or renames exist: notes/public/memory/Unstaged Rename.md",
    "unstaged output untracked",
  )?;
  if status_z(repo, "notes/public")? != status_before {
    return Err("unstaged-rename run changed the status".into());
  }
  head_is(repo, &before)?;

  // Prepare an old modified date, then rename purely.
  fs::rename(&unstaged_rename, &decision)?;
  let old_note = repo.join("old-note");
  {
    let text = fs::read_to_string(&decision)?;
    let mut lines: Vec<String> = Vec::new();
    for line in text.lines() {
      if let Some(rest) = line.strip_prefix("modified: ") {
        let _ = rest;
        lines.push("modified: 2001-01-01".to_owned());
      } else {
        lines.push(line.to_owned());
      }
    }
    let mut joined = lines.join("\n");
    if text.ends_with('\n') {
      joined.push('\n');
    }
    write_text(&old_note, &joined)?;
  }
  fs::copy(&old_note, &decision)?;
  git_checked(
    repo,
    &["add", "--", "notes/public/memory/Decision Test.md"],
    "git add old-date note",
  )?;
  git_checked(
    repo,
    &[
      "commit",
      "--only",
      "-qm",
      "Prepare old modification date",
      "--",
      "notes/public/memory/Decision Test.md",
    ],
    "git commit old-date note",
  )?;
  let pure_rename_before = repo.join("pure-rename-before");
  fs::copy(&decision, &pure_rename_before)?;
  let ui_renamed = memory.join("UI Renamed.md");
  fs::rename(&decision, &ui_renamed)?;
  fs::remove_file(&note)?;
  {
    let text = fs::read_to_string(&independent)?;
    write_text(&new_note, &text.replacen("fact-independent", "fact-new-opt-in", 1))?;
  }
  append_text(&repo.join("unrelated.txt"), "staged outside public\n")?;
  git_checked(repo, &["add", "unrelated.txt"], "git add unrelated again")?;
  let include_before = status_z(repo, "notes/public")?;
  let before = head(repo)?;

  let include_dry = ctx.vault_commit_checked(
    &["--include-moves", "--dry-run"],
    &prj,
    "vault-commit --include-moves --dry-run",
  )?;
  for path in [
    "notes/public/memory/Decision Test.md",
    "notes/public/memory/UI Renamed.md",
    "notes/public/memory/note.md",
    "notes/public/memory/New Note.md",
  ] {
    assert_contains(&include_dry.stdout, path, "include-dry output")?;
  }
  let expected_paths = sorted_lines(&[
    "  notes/public/memory/Decision Test.md".to_owned(),
    "  notes/public/memory/UI Renamed.md".to_owned(),
    "  notes/public/memory/note.md".to_owned(),
    "  notes/public/memory/New Note.md".to_owned(),
  ]);
  let stage_paths = sorted_lines(&section_lines(
    &include_dry.stdout,
    |line| line == "vault-commit: paths to stage:",
    |line| line.starts_with("vault-commit: paths to commit "),
  ));
  let commit_paths = sorted_lines(&section_lines(
    &include_dry.stdout,
    |line| line.starts_with("vault-commit: paths to commit "),
    |line| line.starts_with("vault-commit: dry run"),
  ));
  if !lines_equal(&expected_paths, &stage_paths) {
    return Err(format!("stage paths section differs:\nexpected: {expected_paths:?}\nactual: {stage_paths:?}").into());
  }
  if !lines_equal(&expected_paths, &commit_paths) {
    return Err(
      format!("commit paths section differs:\nexpected: {expected_paths:?}\nactual: {commit_paths:?}").into(),
    );
  }
  if status_z(repo, "notes/public")? != include_before {
    return Err("include-moves dry run changed the status".into());
  }
  files_equal(&pure_rename_before, &ui_renamed)?;
  head_is(repo, &before)?;

  ctx.vault_commit_checked(&["--include-moves"], &prj, "vault-commit --include-moves")?;
  git_checked(
    repo,
    &["show", "--format=", "--name-status", "--find-renames", "HEAD"],
    "git show name-status",
  )?;
  assert_in_head(repo, "HEAD:notes/public/memory/UI Renamed.md")?;
  assert_in_head(repo, "HEAD:notes/public/memory/New Note.md")?;
  assert_not_in_head(repo, "HEAD:notes/public/memory/note.md")?;
  files_equal(&pure_rename_before, &ui_renamed)?;
  show_head_contains(
    repo,
    "HEAD:notes/public/memory/New Note.md",
    &format!("modified: {today}"),
  )?;
  assert_staged(repo, "unrelated.txt")?;

  // Staged rename: dry run reports it, real run keeps bytes pure.
  let staged_rename = memory.join("Staged Rename.md");
  git_checked(
    repo,
    &[
      "mv",
      "notes/public/memory/UI Renamed.md",
      "notes/public/memory/Staged Rename.md",
    ],
    "git mv staged",
  )?;
  let staged_before = repo.join("staged-rename-before");
  fs::copy(&staged_rename, &staged_before)?;
  let staged_dry = ctx.vault_commit_checked(&["--dry-run", "--include-moves"], &prj, "vault-commit staged dry run")?;
  assert_contains(
    &staged_dry.stdout,
    "notes/public/memory/Staged Rename.md",
    "staged dry output",
  )?;
  ctx.vault_commit_checked(&["--include-moves"], &prj, "vault-commit staged rename")?;
  files_equal(&staged_before, &staged_rename)?;
  assert_in_head(repo, "HEAD:notes/public/memory/Staged Rename.md")?;

  // Rename plus edit: the edited rename commits with a fresh date.
  let changed_rename = memory.join("Changed Rename.md");
  git_checked(
    repo,
    &[
      "mv",
      "notes/public/memory/Staged Rename.md",
      "notes/public/memory/Changed Rename.md",
    ],
    "git mv changed",
  )?;
  append_text(&changed_rename, "\nChanged after rename.\n")?;
  ctx.vault_commit_checked(&["--include-moves"], &prj, "vault-commit changed rename")?;
  show_head_contains(
    repo,
    "HEAD:notes/public/memory/Changed Rename.md",
    &format!("modified: {today}"),
  )?;
  show_head_contains(
    repo,
    "HEAD:notes/public/memory/Changed Rename.md",
    "Changed after rename.",
  )?;

  // Deletion via --include-moves.
  git_checked(
    repo,
    &["rm", "-q", "notes/public/memory/New Note.md"],
    "git rm New Note",
  )?;
  let deletion_output = ctx.vault_commit_checked(&["--include-moves"], &prj, "vault-commit deletion")?;
  assert_not_in_head(repo, "HEAD:notes/public/memory/New Note.md")?;
  assert_contains(
    &deletion_output.stdout,
    "notes/public/memory/New Note.md",
    "deletion output",
  )?;

  // An invalid note blocks the move commit without side effects.
  let invalid_move = memory.join("Invalid Move.md");
  fs::rename(&changed_rename, &invalid_move)?;
  let invalid_note = memory.join("Invalid Note.md");
  write_text(&invalid_note, "invalid\n")?;
  let invalid_before = status_z(repo, "notes/public")?;
  let before = head(repo)?;
  let invalid_run = ctx.vault_commit(&["--include-moves"], &prj)?;
  if invalid_run.status == 0 {
    return Err("Expected invalid note to block move commit".into());
  }
  assert_contains(
    &combined(&invalid_run),
    "notes/public/memory/Invalid Note.md: frontmatter:",
    "invalid move output",
  )?;
  if status_z(repo, "notes/public")? != invalid_before {
    return Err("invalid move run changed the status".into());
  }
  head_is(repo, &before)?;
  fs::remove_file(&invalid_note)?;
  fs::rename(&invalid_move, &changed_rename)?;

  // A rename out of the public boundary is rejected.
  create_dir_all(&repo.join("notes/private"))?;
  git_checked(
    repo,
    &[
      "mv",
      "notes/public/memory/Changed Rename.md",
      "notes/private/Outside Rename.md",
    ],
    "git mv outside",
  )?;
  let cross_before = status_z(repo, "content")?;
  let before = head(repo)?;
  let cross_run = ctx.vault_commit(&["--include-moves"], &prj)?;
  if cross_run.status == 0 {
    return Err("Expected cross-boundary rename to be rejected".into());
  }
  assert_contains(
    &combined(&cross_run),
    "vault-commit: rename crosses public boundary:",
    "cross-boundary output",
  )?;
  if status_z(repo, "content")? != cross_before {
    return Err("cross-boundary run changed the status".into());
  }
  head_is(repo, &before)?;
  git_checked(repo, &["reset", "--hard", "-q", "HEAD"], "git reset hard 2")?;

  // Template moves require manual handling.
  let templates = repo.join("notes/public/_templates");
  create_dir_all(&templates)?;
  write_text(&templates.join("original.md"), "unexpanded template\n")?;
  git_checked(
    repo,
    &["add", "--", "notes/public/_templates/original.md"],
    "git add template",
  )?;
  git_checked(
    repo,
    &[
      "commit",
      "--only",
      "-qm",
      "Prepare template",
      "--",
      "notes/public/_templates/original.md",
    ],
    "git commit template",
  )?;
  git_checked(
    repo,
    &[
      "mv",
      "notes/public/_templates/original.md",
      "notes/public/_templates/renamed.md",
    ],
    "git mv template",
  )?;
  let before = head(repo)?;
  let template_run = ctx.vault_commit(&["--include-moves"], &prj)?;
  if template_run.status == 0 {
    return Err("Expected template move to require manual handling".into());
  }
  assert_contains(
    &combined(&template_run),
    "vault-commit: handle template moves manually",
    "template move output",
  )?;
  head_is(repo, &before)?;
  git_checked(repo, &["reset", "--hard", "-q", "HEAD"], "git reset hard 3")?;

  // External vault selection via APP_VAULT_ROOT.
  write_text(&memory.join("invalid.md"), "invalid\n")?;
  let external = repo.join("external");
  create_dir_all(&external.join("public"))?;
  let before = head(repo)?;
  let external_value = s(&external);
  let external_envs = [
    ("PRJ_ROOT", repo_value.as_str()),
    ("APP_VAULT_ROOT", external_value.as_str()),
  ];
  // vault_commit() unsets APP_VAULT_ROOT; set it explicitly through a
  // direct run for the external cases.
  let external_output = run_vault_commit(&ctx, &[], &external_envs, &["APP_CONFIG"])?;
  assert_contains(
    &external_output.stdout,
    "vault-commit: no changed public Markdown notes",
    "external output",
  )?;
  head_is(repo, &before)?;
  create_dir_all(&external.join("public/memory"))?;
  write_text(&external.join("public/memory/invalid.md"), "invalid\n")?;
  let invalid_external = run_vault_commit(&ctx, &[], &external_envs, &["APP_CONFIG"])?;
  if invalid_external.status == 0 {
    return Err("Expected invalid note in selected vault to block commit".into());
  }
  head_is(repo, &before)?;
  assert_contains(
    &combined(&invalid_external),
    "external/public/memory/invalid.md: frontmatter:",
    "external invalid output",
  )?;
  fs::remove_file(external.join("public/memory/invalid.md"))?;
  {
    let text = fs::read_to_string(&independent)?;
    let mut body = text.replacen("fact-independent", "fact-external-vault", 1);
    body.push_str("\nExternal change.\n");
    write_text(&external.join("public/memory/external.md"), &body)?;
  }
  let external_commit = run_vault_commit(
    &ctx,
    &["--vault-root", &s(&external)],
    &prj,
    &["APP_VAULT_ROOT", "APP_CONFIG"],
  )?;
  if external_commit.status != 0 {
    return Err(
      format!(
        "external vault commit failed: {}\n{}",
        external_commit.stdout, external_commit.stderr
      )
      .into(),
    );
  }
  assert_in_head(repo, "HEAD:external/public/memory/external.md")?;
  show_head_contains(
    repo,
    "HEAD:external/public/memory/external.md",
    &format!("modified: {today}"),
  )?;
  show_head_contains(repo, "HEAD:external/public/memory/external.md", "External change.")?;
  assert_not_in_head(repo, "HEAD:notes/public/memory/invalid.md")?;
  fs::remove_file(memory.join("invalid.md"))?;

  external_config_cases(source_root, repo, &external, &ctx)?;
  root_vault_case(source_root, &vault_bin, &today)?;

  println!("vault commit helper: passed");
  Ok(())
}

fn run_vault_commit(ctx: &Ctx<'_>, args: &[&str], envs: &[(&str, &str)], unset: &[&str]) -> Result<Captured> {
  let mut command = vec![s(ctx.script)];
  command.extend(args.iter().map(|arg| (*arg).to_owned()));
  run_in_dir(&command, ctx.repo, envs, unset)
}

fn run_real_script(
  source_root: &Path,
  repo: &Path,
  args: &[&str],
  envs: &[(&str, &str)],
  unset: &[&str],
) -> Result<Captured> {
  let mut command = vec![s(&source_root.join("build/vault-commit.sh"))];
  command.extend(args.iter().map(|arg| (*arg).to_owned()));
  run_in_dir(&command, repo, envs, unset)
}

fn external_config_cases(source_root: &Path, repo: &Path, external: &Path, ctx: &Ctx<'_>) -> Result<()> {
  let config_file = repo.join("selected-vault.toml");
  write_text(
    &config_file,
    &format!("default = 'external'\n[vaults.external]\npath = '{}'\n", s(external)),
  )?;
  let external_memory = external.join("public/memory");
  write_text(&external_memory.join("config-selected-invalid.md"), "invalid\n")?;

  let prj = s(repo);
  let config_value = s(&config_file);
  let missing = s(&repo.join("missing.toml"));
  let marker = "external/public/memory/config-selected-invalid.md: frontmatter:";

  // APP_CONFIG selects the vault (real checkout helper).
  let via_env = run_real_script(
    source_root,
    repo,
    &["--dry-run"],
    &[("PRJ_ROOT", prj.as_str()), ("APP_CONFIG", config_value.as_str())],
    &["APP_VAULT_ROOT"],
  )?;
  if via_env.status == 0 {
    return Err("Expected config-selected invalid note to block commit".into());
  }
  assert_contains(&combined(&via_env), marker, "APP_CONFIG output")?;

  // Explicit --config selects the vault.
  let via_flag = run_real_script(
    source_root,
    repo,
    &["--dry-run", "--config", &config_value],
    &[("PRJ_ROOT", prj.as_str())],
    &["APP_VAULT_ROOT", "APP_CONFIG"],
  )?;
  if via_flag.status == 0 {
    return Err("Expected explicit-config invalid note to block commit".into());
  }
  assert_contains(&combined(&via_flag), marker, "--config output")?;

  // A missing explicit config fails closed.
  let missing_run = run_real_script(
    source_root,
    repo,
    &["--config", &missing],
    &[("PRJ_ROOT", prj.as_str())],
    &["APP_VAULT_ROOT", "APP_CONFIG"],
  )?;
  if missing_run.status == 0 {
    return Err("Expected missing explicit config to fail".into());
  }
  assert_contains(
    &combined(&missing_run),
    "could not read the vault config",
    "missing config output",
  )?;

  fs::remove_file(external_memory.join("config-selected-invalid.md"))?;
  append_text(&external_memory.join("external.md"), "\nConfig selected change.\n")?;
  append_text(&repo.join("unrelated.txt"), "still staged\n")?;
  git_checked(repo, &["add", "unrelated.txt"], "git add unrelated final")?;
  let before = head(repo)?;
  let committed = run_real_script(
    source_root,
    repo,
    &[],
    &[("PRJ_ROOT", prj.as_str()), ("APP_CONFIG", config_value.as_str())],
    &["APP_VAULT_ROOT"],
  )?;
  if committed.status != 0 {
    return Err(
      format!(
        "config-selected commit failed: {}\n{}",
        committed.stdout, committed.stderr
      )
      .into(),
    );
  }
  assert_in_head(repo, "HEAD:external/public/memory/external.md")?;
  show_head_contains(
    repo,
    "HEAD:external/public/memory/external.md",
    "Config selected change.",
  )?;
  assert_staged(repo, "unrelated.txt")?;
  let after = head(repo)?;
  if after == before {
    return Err("config-selected commit did not advance HEAD".into());
  }
  let _ = ctx;
  Ok(())
}

fn root_vault_case(source_root: &Path, vault_bin: &Path, today: &str) -> Result<()> {
  let repo2 = temp_root("vault-commit-root-suite-")?;
  let outcome = root_vault_case_inner(source_root, vault_bin, today, &repo2);
  let _ = fs::remove_dir_all(&repo2);
  outcome
}

fn root_vault_case_inner(source_root: &Path, vault_bin: &Path, today: &str, repo2: &Path) -> Result<()> {
  create_dir_all(&repo2.join("build"))?;
  create_dir_all(&repo2.join("public/memory"))?;
  fs::copy(vault_bin, repo2.join("build/validate-vault"))?;
  fs::copy(
    source_root.join("build/vault-commit.sh"),
    repo2.join("build/vault-commit.sh"),
  )?;
  fs::copy(source_root.join(".rumdl.toml"), repo2.join(".rumdl.toml"))?;
  git_checked(repo2, &["init", "-q"], "git init root vault")?;
  git_checked(repo2, &["config", "user.name", "Vault test"], "git config name 2")?;
  git_checked(
    repo2,
    &["config", "user.email", "vault-test@example.invalid"],
    "git config email 2",
  )?;
  let root_note = "\
---\nid: fact-root-vault\ntype: fact\ntitle: Root vault\ncreated: 2020-01-01\nmodified: 2020-01-01\nauthor: manual\nsource_tool: manual\nvisibility: public\nlifecycle: draft\ntags: []\n---\n\nOriginal.\n";
  write_text(&repo2.join("public/memory/root.md"), root_note)?;
  git_checked(repo2, &["add", "."], "git add root vault")?;
  git_checked(repo2, &["commit", "-qm", "Initial root vault"], "git commit root vault")?;
  append_text(&repo2.join("public/memory/root.md"), "\nRoot change.\n")?;
  let repo2_value = s(repo2);
  let mut argv = vec![s(&repo2.join("build/vault-commit.sh"))];
  let _ = &mut argv;
  let output = run_checked_in_dir(
    &argv,
    repo2,
    &[
      ("PRJ_ROOT", repo2_value.as_str()),
      ("APP_VAULT_ROOT", repo2_value.as_str()),
    ],
    &["APP_CONFIG"],
    "vault-commit at git root",
  )?;
  let _ = output;
  show_head_contains(repo2, "HEAD:public/memory/root.md", &format!("modified: {today}"))?;
  show_head_contains(repo2, "HEAD:public/memory/root.md", "Root change.")?;
  Ok(())
}

fn main() -> ExitCode {
  finish(run_all())
}
