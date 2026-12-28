//! Scenario suite for `check-brand`: the checker passes a clean tree and
//! fails a tree whose Rust source leaks the legacy brand token. Uses an
//! anonymous fixture root mirroring the scan surfaces, passed via the
//! checker's optional root argument, instead of the repository itself, so
//! the suite is independent of the tracked tree's current brand state.

#[allow(dead_code)]
#[path = "suite_support/common.rs"]
mod common;

use {
  common::{
    Captured,
    Result,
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

fn run_brand_check(root: &Path) -> Result<Captured> {
  let argv = common::cargo_bin_argv(&repo_root(), "check-brand", &[root.to_string_lossy().into_owned()]);
  run(&argv, &[], &[])
}

fn scenario(label: &str, source: Option<&str>, expected_status: i32) -> Result<()> {
  let root = temp_root("check-brand-suite")?;
  // Mirror the checker's scan surfaces so a missing surface cannot fail
  // the clean scenario.
  for surface in [
    "interfaces",
    "controller",
    "macros",
    "configuration",
    "xtask",
    "build",
    "docker",
  ] {
    fs::create_dir_all(root.join(surface))?;
  }
  for file in ["flake.nix", ".envrc", "compose.yaml"] {
    write_text(&root.join(file), "")?;
  }
  if let Some(source) = source {
    write_text(&root.join("interfaces").join("leak.rs"), source)?;
  }
  let captured = run_brand_check(&root)?;
  let _ = fs::remove_dir_all(&root);
  if captured.status == expected_status {
    eprintln!("ok: {label} (rc={})", captured.status);
    Ok(())
  } else {
    Err(
      format!(
        "{label}: expected rc={expected_status}, got rc={} (stdout: {}; stderr: {})",
        captured.status,
        captured.stdout.trim(),
        captured.stderr.trim()
      )
      .into(),
    )
  }
}

fn run_all() -> Result<()> {
  scenario("clean tree passes", None, 0)?;
  // The legacy brand token, assembled at runtime so this suite's own
  // source stays brand-clean.
  let legacy = ["s", "o", "t"].concat();
  let leaked = format!("pub const LEAKED: &str = \"{legacy}-leak\";\n");
  scenario("legacy brand token fails", Some(&leaked), 1)?;
  eprintln!("check-brand suite: all scenarios passed");
  Ok(())
}

fn main() -> ExitCode {
  finish(run_all())
}
