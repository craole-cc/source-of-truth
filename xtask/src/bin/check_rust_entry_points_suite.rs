//! Scenario suite for `check-rust-entry-points`: Rust port of the
//! former `tests/check-rust-entry-points.sh`. Builds synthetic
//! rustdoc fixtures (library layouts with stray implementation, and
//! binary-crate `main.rs` shapes) and requires the checker to accept
//! the valid shapes and reject each invalid one by name.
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
    run_checked,
    temp_root,
    write_text,
  },
  std::{
    fs,
    path::{
      Path,
      PathBuf,
    },
    process::ExitCode,
  },
};

const CHECKER: &str = "check-rust-entry-points";

fn rustdoc_json(out_dir: &Path, crate_name: &str, entry: &Path) -> Result<PathBuf> {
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
    out_dir.to_string_lossy().into_owned(),
    entry.to_string_lossy().into_owned(),
  ];
  run_checked(&argv, &[], &[], "rustdoc JSON generation")?;
  Ok(out_dir.join(format!("{crate_name}.json")))
}

fn run_checker(root: &Path, json: &Path) -> Result<common::Captured> {
  run(
    &cargo_bin_argv(root, CHECKER, &[json.to_string_lossy().into_owned()]),
    &[],
    &[],
  )
}

fn expect_pass(root: &Path, json: &Path, label: &str) -> Result<()> {
  let captured = run_checker(root, json)?;
  if captured.status != 0 {
    return Err(format!("{label}:\nstdout:\n{}\nstderr:\n{}", captured.stdout, captured.stderr).into());
  }
  Ok(())
}

fn expect_fail(root: &Path, json: &Path, expected: &str, needles: &[&str]) -> Result<()> {
  let captured = run_checker(root, json)?;
  if captured.status == 0 {
    return Err(expected.into());
  }
  for needle in needles {
    assert_contains(&captured.stderr, needle, expected)?;
  }
  Ok(())
}

fn run_all() -> Result<()> {
  let root = repo_root();
  run_checked(
    &cargo_test_bin_argv(&root, CHECKER),
    &[],
    &[],
    "check-rust-entry-points unit tests",
  )?;
  let scratch = temp_root("check-rust-entry-points-")?;
  let outcome = run_scenarios(&root, &scratch);
  let _ = fs::remove_dir_all(&scratch);
  outcome
}

fn run_scenarios(root: &Path, scratch: &Path) -> Result<()> {
  let src = scratch.join("src");
  let feature = src.join("feature");
  create_dir_all(&feature)?;
  let lib = src.join("lib.rs");
  let valid_lib = "pub mod error;\npub mod feature;\n";
  write_text(&lib, valid_lib)?;
  write_text(&src.join("error.rs"), "pub struct Error;\n")?;
  write_text(&feature.join("mod.rs"), "pub mod leaf;\n")?;
  write_text(&feature.join("leaf.rs"), "pub fn work() {}\n")?;
  let doc = scratch.join("doc");

  // Valid library layout passes.
  let json = rustdoc_json(&doc, "entry_fixture", &lib)?;
  expect_pass(root, &json, "valid library layout was rejected")?;

  // Implementation in the crate root must fail even if it is private.
  write_text(
    &lib,
    "pub mod error;\npub mod feature;\nfn accidental_root_logic() {}\n",
  )?;
  let json = rustdoc_json(&doc, "entry_fixture", &lib)?;
  expect_fail(
    root,
    &json,
    "Expected implementation in lib.rs to be rejected",
    &["accidental_root_logic"],
  )?;

  // A crate with no error module must fail.
  write_text(&lib, "pub mod feature;\n")?;
  let json = rustdoc_json(&doc, "entry_fixture", &lib)?;
  expect_fail(
    root,
    &json,
    "Expected a missing crate-root error module to be rejected",
    &["expected exactly one crate-root error module"],
  )?;
  write_text(&lib, valid_lib)?;

  // Implementation items in mod.rs must fail even when private.
  write_text(&feature.join("mod.rs"), "pub mod leaf;\nfn accidental_logic() {}\n")?;
  let json = rustdoc_json(&doc, "entry_fixture", &lib)?;
  expect_fail(
    root,
    &json,
    "Expected implementation in mod.rs to be rejected",
    &["accidental_logic"],
  )?;

  // An inline error module does not satisfy the error.rs layout.
  write_text(&lib, "pub mod error { pub struct Error; }\npub mod feature;\n")?;
  let json = rustdoc_json(&doc, "entry_fixture", &lib)?;
  expect_fail(
    root,
    &json,
    "Expected inline error module to be rejected",
    &["implemented in error.rs"],
  )?;

  run_binary_scenarios(root, scratch)
}

fn run_binary_scenarios(root: &Path, scratch: &Path) -> Result<()> {
  let bin = scratch.join("bin");
  let bin_doc = scratch.join("bin-doc");
  create_dir_all(&bin)?;
  let main_rs = bin.join("main.rs");
  write_text(&bin.join("error.rs"), "pub struct Error;\n")?;
  write_text(
    &bin.join("app.rs"),
    "pub fn prepare() {}\npub fn should_start() -> bool { true }\npub fn run() {}\n",
  )?;

  // Binary main is the single orchestration function allowed in main.rs.
  write_text(
    &main_rs,
    "mod error;\nmod app;\nfn main() {\n  app::prepare();\n  if app::should_start() {\n    app::run();\n  }\n}\n",
  )?;
  let json = rustdoc_json(&bin_doc, "entry_binary", &main_rs)?;
  expect_pass(root, &json, "valid binary main was rejected")?;

  // Only the direct main definition is exempt; helpers are not.
  write_text(
    &main_rs,
    "mod error;\nmod app;\nfn main() { app::run(); }\nfn local_helper() { app::prepare(); }\n",
  )?;
  let json = rustdoc_json(&bin_doc, "entry_binary", &main_rs)?;
  expect_fail(
    root,
    &json,
    "Expected a helper function in binary main.rs to be rejected",
    &["local_helper"],
  )?;

  // A nested main.rs function named main is not the entry point.
  create_dir_all(&bin.join("nested"))?;
  write_text(&bin.join("nested/main.rs"), "pub fn main() {}\n")?;
  write_text(
    &main_rs,
    "mod error;\nmod app;\n#[path = \"nested/main.rs\"] mod nested;\nfn main() { if app::should_start() { nested::main(); } }\n",
  )?;
  let json = rustdoc_json(&bin_doc, "entry_binary", &main_rs)?;
  expect_fail(
    root,
    &json,
    "Expected nested main.rs function to be rejected",
    &["nested/main.rs", "defines function main"],
  )?;

  // A binary may re-export its main orchestration from an implementation module.
  write_text(&main_rs, "mod error;\nmod app;\npub use app::main;\n")?;
  write_text(
    &bin.join("app.rs"),
    "pub fn main() {\n  prepare();\n  if should_start() { run(); }\n}\nfn prepare() {}\nfn should_start() -> bool { true }\nfn run() {}\n",
  )?;
  let json = rustdoc_json(&bin_doc, "entry_binary", &main_rs)?;
  expect_pass(root, &json, "re-exported binary main was rejected")
}

fn main() -> ExitCode {
  finish(run_all())
}
