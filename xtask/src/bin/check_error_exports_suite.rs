//! Scenario suite for `check-error-exports`: Rust port of the former
//! `tests/check-error-exports.sh`. Exercises the parser against real
//! rustdoc JSON from the selected toolchain: a public error module, a
//! private crate-root error module (public children must not count as
//! exports), and a public module with a second public item.
#[allow(dead_code)]
#[path = "suite_support/common.rs"]
mod common;

use {
  common::{
    Result,
    assert_contains,
    assert_not_contains,
    cargo_bin_argv,
    cargo_test_bin_argv,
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

const CHECKER: &str = "check-error-exports";

fn rustdoc_json(scratch: &Path, crate_name: &str, entry: &Path) -> Result<String> {
  let argv = vec![
    "rustdoc".to_owned(),
    "--edition".to_owned(),
    "2024".to_owned(),
    "--crate-name".to_owned(),
    crate_name.to_owned(),
    "-Z".to_owned(),
    "unstable-options".to_owned(),
    "--output-format".to_owned(),
    "json".to_owned(),
    "--document-private-items".to_owned(),
    "-o".to_owned(),
    scratch.to_string_lossy().into_owned(),
    entry.to_string_lossy().into_owned(),
  ];
  run_checked(&argv, &[], &[], "rustdoc JSON generation")?;
  Ok(
    scratch
      .join(format!("{crate_name}.json"))
      .to_string_lossy()
      .into_owned(),
  )
}

fn run_checker(root: &Path, json: &str) -> Result<common::Captured> {
  run(&cargo_bin_argv(root, CHECKER, &[json.to_owned()]), &[], &[])
}

fn run_all() -> Result<()> {
  let root = repo_root();
  // The checker's own unit tests run first, as in the shell suite.
  run_checked(
    &cargo_test_bin_argv(&root, CHECKER),
    &[],
    &[],
    "check-error-exports unit tests",
  )?;
  let scratch = temp_root("check-error-exports-")?;
  let outcome = run_scenarios(&root, &scratch);
  let _ = fs::remove_dir_all(&scratch);
  outcome
}

fn run_scenarios(root: &Path, scratch: &Path) -> Result<()> {
  // A public crate-root error module passes.
  let lib = scratch.join("lib.rs");
  write_text(
    &lib,
    "pub mod error {\n    pub struct Error;\n    pub struct Report;\n    pub struct Result;\n}\n",
  )?;
  let json = rustdoc_json(scratch, "export_smoke", &lib)?;
  let captured = run_checker(root, &json)?;
  if captured.status != 0 {
    return Err(
      format!(
        "checker rejected the public error module:\nstdout:\n{}\nstderr:\n{}",
        captured.stdout, captured.stderr
      )
      .into(),
    );
  }

  // Public children of a private parent are not externally visible exports.
  write_text(&lib, "mod error;\n")?;
  write_text(
    &scratch.join("error.rs"),
    "pub struct Error;\npub struct Report;\npub struct Result;\npub fn internal_helper() {}\n",
  )?;
  let json = rustdoc_json(scratch, "export_smoke", &lib)?;
  let captured = run_checker(root, &json)?;
  if captured.status == 0 {
    return Err("Expected the private error module to fail the public export check".into());
  }
  assert_contains(
    &captured.stderr,
    "crate-root error module is not publicly visible",
    "private error module diagnostics",
  )?;
  assert_not_contains(&captured.stderr, "internal_helper", "private error module diagnostics").map_err(|_| {
    format!(
      "A public child of a private module was reported as an external export:\n{}",
      captured.stderr
    )
  })?;

  // A second public item in the error module is rejected by the same format.
  let _ = fs::remove_file(scratch.join("error.rs"));
  write_text(
    &lib,
    "pub mod error {\n    pub struct Error;\n    pub struct Report;\n    pub struct Result;\n    pub mod prelude {}\n}\n",
  )?;
  let json = rustdoc_json(scratch, "export_smoke", &lib)?;
  let captured = run_checker(root, &json)?;
  if captured.status == 0 {
    return Err("Expected a public error helper to be rejected".into());
  }
  assert_contains(&captured.stderr, "prelude", "public helper diagnostics")
}

fn main() -> ExitCode {
  finish(run_all())
}
