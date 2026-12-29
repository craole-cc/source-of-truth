//! Scenario suite for `check-rules-budget`: Rust port of the former
//! `tests/check-rules-budget.sh`. Drives the real checker against
//! fixture rule libraries (byte/token budgets, frontmatter validity,
//! missing tokenizer cache) and against configured vaults via
//! `APP_CONFIG` / `APP_VAULT_ROOT`, asserting stdout/stderr markers.
#[allow(dead_code)]
#[path = "suite_support/common.rs"]
mod common;

use {
  common::{
    Result,
    assert_contains,
    cargo_bin_argv,
    cargo_test_bin_argv,
    create_dir_all,
    finish,
    repo_root,
    run,
    temp_root,
    write_text,
  },
  std::{
    fs,
    path::Path,
    process::ExitCode,
  },
};

const CHECKER: &str = "check-rules-budget";

fn write_rule(path: &Path, always: &str, body: &str) -> Result<()> {
  if let Some(parent) = path.parent() {
    create_dir_all(parent)?;
  }
  write_text(path, &format!("---\nalways: {always}\n---\n{body}\n"))
}

fn run_checker(root: &Path, args: &[String], envs: &[(&str, &str)], unset: &[&str]) -> Result<common::Captured> {
  run(&cargo_bin_argv(root, CHECKER, args), envs, unset)
}

fn expect_fail(
  root: &Path,
  args: &[String],
  envs: &[(&str, &str)],
  unset: &[&str],
  expected: &str,
  needle: &str,
) -> Result<()> {
  let captured = run_checker(root, args, envs, unset)?;
  if captured.status == 0 {
    return Err(expected.into());
  }
  let combined = format!("{}{}", captured.stdout, captured.stderr);
  assert_contains(&combined, needle, expected)
}

fn s(path: &Path) -> String {
  path.to_string_lossy().into_owned()
}

fn run_all() -> Result<()> {
  let root = repo_root();
  let base = temp_root("check-rules-budget-")?;
  let outcome = run_scenarios(&root, &base);
  let _ = fs::remove_dir_all(&base);
  outcome
}

#[allow(clippy::too_many_lines)] // scenario script; steps mirror the shell original
fn run_scenarios(root: &Path, base: &Path) -> Result<()> {
  let library = base.join("library");
  let core = library.join("public/rules/rust/core.md");
  write_rule(&core, "true", "short core")?;
  write_rule(
    &library.join("internal/rules/common/extra.md"),
    "false",
    "This rule is not always delivered.",
  )?;
  write_rule(&library.join("public/memory/note.md"), "true", "Memory is not a rule.")?;

  // Within budget: report lines on stdout.
  let captured = run_checker(
    root,
    &[
      "--library".to_owned(),
      s(&library),
      "--max-bytes".to_owned(),
      "100".to_owned(),
    ],
    &[],
    &[],
  )?;
  if captured.status != 0 {
    return Err(
      format!(
        "checker rejected the within-budget library:\nstdout:\n{}\nstderr:\n{}",
        captured.stdout, captured.stderr
      )
      .into(),
    );
  }
  assert_contains(&captured.stdout, "always-on rules:", "within-budget report")?;
  assert_contains(&captured.stdout, "o200k_base tokens", "within-budget report")?;

  // Byte budget exceeded.
  expect_fail(
    root,
    &[
      "--library".to_owned(),
      s(&library),
      "--max-bytes".to_owned(),
      "10".to_owned(),
    ],
    &[],
    &[],
    "Expected an over-budget always-on rule to fail.",
    "UTF-8 source bytes",
  )?;

  // Token budget exceeded (50 x's under a 1-token cap).
  write_rule(&core, "true", &"x".repeat(50))?;
  expect_fail(
    root,
    &[
      "--library".to_owned(),
      s(&library),
      "--max-bytes".to_owned(),
      "1000".to_owned(),
      "--max-tokens".to_owned(),
      "1".to_owned(),
    ],
    &[],
    &[],
    "Expected an over-budget always-on rule token count to fail.",
    "o200k_base tokens; maximum is 1",
  )?;

  // Missing tokenizer cache fails closed.
  let missing_cache = base.join("missing-tokenizer-cache");
  let missing_value = s(&missing_cache);
  expect_fail(
    root,
    &["--library".to_owned(), s(&library)],
    &[("TIKTOKEN_CACHE_DIR", missing_value.as_str())],
    &[],
    "Expected a missing tokenizer cache to fail closed.",
    "cannot resolve the pinned o200k_base tokenizer cache",
  )?;

  // The checker's unit tests (corrupted-vocabulary digest included).
  let unit = run(&cargo_test_bin_argv(root, CHECKER), &[], &[])?;
  if unit.status != 0 {
    return Err(
      format!(
        "check-rules-budget unit tests failed:\nstdout:\n{}\nstderr:\n{}",
        unit.stdout, unit.stderr
      )
      .into(),
    );
  }

  // Malformed always metadata fails closed (frontmatter-only fixture).
  write_text(&core, "---\nalways: maybe\n---\n")?;
  expect_fail(
    root,
    &["--library".to_owned(), s(&library)],
    &[],
    &[],
    "Expected malformed always metadata to fail closed.",
    "must be one canonical",
  )?;

  // Configured external vault (via APP_CONFIG) drives the default library.
  let configured = base.join("configured");
  let override_dir = base.join("override");
  let padded_body = "x".repeat(2049);
  write_rule(&configured.join("public/rules/rust/core.md"), "true", &padded_body)?;
  write_rule(&override_dir.join("public/rules/rust/core.md"), "true", "short")?;
  let config = base.join("config.toml");
  write_text(
    &config,
    &format!("default = 'external'\n[vaults.external]\npath = '{}'\n", s(&configured)),
  )?;
  let config_value = s(&config);
  let configured_core = s(&configured.join("public/rules/rust/core.md"));
  expect_fail(
    root,
    &[],
    &[("APP_CONFIG", config_value.as_str())],
    &["APP_VAULT_ROOT"],
    "Expected the configured external vault to exceed the budget.",
    &configured_core,
  )?;

  // APP_VAULT_ROOT overrides the configured vault.
  let override_value = s(&override_dir);
  let captured = run_checker(
    root,
    &[],
    &[
      ("APP_CONFIG", config_value.as_str()),
      ("APP_VAULT_ROOT", override_value.as_str()),
    ],
    &[],
  )?;
  if captured.status != 0 {
    return Err(
      format!(
        "checker rejected the vault override library:\nstdout:\n{}\nstderr:\n{}",
        captured.stdout, captured.stderr
      )
      .into(),
    );
  }
  assert_contains(&captured.stdout, "always-on rules:", "vault override report")?;

  // A missing config fails even with a vault override.
  let missing_config = s(&base.join("missing.toml"));
  expect_fail(
    root,
    &[],
    &[
      ("APP_CONFIG", missing_config.as_str()),
      ("APP_VAULT_ROOT", override_value.as_str()),
    ],
    &[],
    "Expected a missing config to fail even with a vault override.",
    "could not read the vault config",
  )
}

fn main() -> ExitCode {
  finish(run_all())
}
