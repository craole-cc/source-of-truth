//! Verifies the `dev-env` binary's script-directory aliases
//! (`PRJ_BUILDIR` vs explicit `PRJ_SCRIPTS`) and their precedence:
//! apply-mode exports are evaluated in a shell and the resulting
//! variables (plus PATH placement, and no wrapper generation
//! without `PRJ_PREFIX`) are asserted. Replaces the former
//! `build/env.sh` sourcing checks from the shell-era suite.

#[allow(dead_code)]
#[path = "suite_support/common.rs"]
mod common;

use {
  common::{
    Result,
    cargo_bin_argv,
    create_dir_all,
    finish,
    repo_root,
    run_checked,
    temp_root,
  },
  std::{
    fs,
    path::Path,
    process::ExitCode,
  },
};

const EVAL_SCRIPT: &str = "eval \"$1\"; \
  [ \"$PRJ_SCRIPTS\" = \"$PRJ_BUILDIR\" ] && \
  [ \"$PRJ_SCRIPTS\" = \"$2\" ] && \
  case \":$PATH:\" in *\":$2:\"*) ;; *) exit 1 ;; esac";

fn s(path: &Path) -> String {
  path.to_string_lossy().into_owned()
}

fn apply_exports(root: &Path, envs: &[(&str, &str)], unset: &[&str], label: &str) -> Result<String> {
  let argv = cargo_bin_argv(root, "dev-env", &[]);
  let captured = run_checked(&argv, envs, unset, label)?;
  Ok(captured.stdout)
}

fn check_eval(exports: &str, scripts_value: &str, label: &str) -> Result<()> {
  let argv = vec![
    "sh".to_owned(),
    "-c".to_owned(),
    EVAL_SCRIPT.to_owned(),
    "sh".to_owned(),
    exports.to_owned(),
    scripts_value.to_owned(),
  ];
  run_checked(&argv, &[], &[], label)?;
  Ok(())
}

fn run_all() -> Result<()> {
  let root = repo_root();
  let base = temp_root("environment-suite-")?;
  let outcome = run_scenario(&root, &base);
  let _ = fs::remove_dir_all(&base);
  outcome
}

fn run_scenario(root: &Path, base: &Path) -> Result<()> {
  let scripts_dir = base.join("scripts with spaces");
  create_dir_all(&scripts_dir)?;
  let base_value = s(base);
  let scripts_value = s(&scripts_dir);

  // PRJ_BUILDIR alone: PRJ_SCRIPTS derives from it.
  let exports = apply_exports(
    root,
    &[
      ("PRJ_ROOT", base_value.as_str()),
      ("PRJ_BUILDIR", scripts_value.as_str()),
    ],
    &["PRJ_SCRIPTS", "PRJ_PREFIX", "PRJ_COMMANDS"],
    "dev-env PRJ_BUILDIR alias",
  )?;
  if !exports.contains(&format!("export PRJ_SCRIPTS='{scripts_value}'")) {
    return Err(format!("PRJ_SCRIPTS export missing or wrong:\n{exports}").into());
  }
  if !exports.contains(&format!("export PRJ_BUILDIR='{scripts_value}'")) {
    return Err(format!("PRJ_BUILDIR export missing or wrong:\n{exports}").into());
  }
  check_eval(&exports, &scripts_value, "dev-env PRJ_BUILDIR alias (eval)")?;

  // Explicit PRJ_SCRIPTS wins over a bogus PRJ_BUILDIR.
  let ignored = s(&base.join("ignored"));
  let exports = apply_exports(
    root,
    &[
      ("PRJ_ROOT", base_value.as_str()),
      ("PRJ_SCRIPTS", scripts_value.as_str()),
      ("PRJ_BUILDIR", ignored.as_str()),
    ],
    &["PRJ_PREFIX", "PRJ_COMMANDS"],
    "dev-env PRJ_SCRIPTS precedence",
  )?;
  if exports.contains("ignored") {
    return Err(format!("bogus PRJ_BUILDIR leaked into exports:\n{exports}").into());
  }
  check_eval(&exports, &scripts_value, "dev-env PRJ_SCRIPTS precedence (eval)")?;

  // Without PRJ_PREFIX no wrappers are generated.
  if base.join(".cache").join("bin").exists() {
    return Err("wrappers generated without PRJ_PREFIX".into());
  }

  println!("script directory aliases and precedence: passed");
  Ok(())
}

fn main() -> ExitCode {
  finish(run_all())
}
