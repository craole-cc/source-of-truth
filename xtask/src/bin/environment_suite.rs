//! Port of `tests/environment.sh`: verifies `build/env.sh` script
//! directory aliases (`PRJ_BUILDIR` vs explicit `PRJ_SCRIPTS`) and
//! their precedence, in a copied scripts directory whose path
//! contains spaces. The subject under test is still the shell
//! `env.sh` (converted in the build-commands wave); this harness is
//! Rust.
#[allow(dead_code)]
#[path = "suite_support/common.rs"]
mod common;

use {
  common::{
    Result,
    create_dir_all,
    finish,
    repo_root,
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

const SOURCE_BUILDIR: &str = ". \"$PRJ_BUILDIR/env.sh\"; [ \"$PRJ_SCRIPTS\" = \"$PRJ_BUILDIR\" ]";
const SOURCE_SCRIPTS: &str = ". \"$PRJ_SCRIPTS/env.sh\"; [ \"$PRJ_SCRIPTS\" = \"$PRJ_BUILDIR\" ]";

fn s(path: &Path) -> String {
  path.to_string_lossy().into_owned()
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
  for name in ["env.sh", "print.sh"] {
    fs::copy(root.join("build").join(name), scripts_dir.join(name))?;
  }
  write_text(&scripts_dir.join("toolchain.sh"), "#!/bin/sh\nexit 0\n")?;
  let base_value = s(base);
  let scripts_value = s(&scripts_dir);
  // PRJ_BUILDIR alone: PRJ_SCRIPTS derives from it.
  run_checked(
    &["sh".to_owned(), "-c".to_owned(), SOURCE_BUILDIR.to_owned()],
    &[
      ("PRJ_ROOT", base_value.as_str()),
      ("PRJ_BUILDIR", scripts_value.as_str()),
    ],
    &["PRJ_SCRIPTS", "PRJ_PREFIX"],
    "env.sh PRJ_BUILDIR alias",
  )?;

  // Explicit PRJ_SCRIPTS wins over a bogus PRJ_BUILDIR.
  let ignored = s(&base.join("ignored"));
  run_checked(
    &["sh".to_owned(), "-c".to_owned(), SOURCE_SCRIPTS.to_owned()],
    &[
      ("PRJ_ROOT", base_value.as_str()),
      ("PRJ_SCRIPTS", scripts_value.as_str()),
      ("PRJ_BUILDIR", ignored.as_str()),
    ],
    &["PRJ_PREFIX"],
    "env.sh PRJ_SCRIPTS precedence",
  )?;

  println!("script directory aliases and precedence: passed");
  Ok(())
}

fn main() -> ExitCode {
  finish(run_all())
}
