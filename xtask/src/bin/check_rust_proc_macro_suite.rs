//! Scenario suite for the proc-macro crate shape: Rust port of the
//! former `tests/check-rust-proc-macro.sh`. The required root macro
//! passes all three wiring checkers; unrelated root logic and a
//! direct dependency import in `lib.rs` are rejected by name.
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
    path::{
      Path,
      PathBuf,
    },
    process::ExitCode,
  },
};

const LIB_RS: &str = "\
mod error;
mod module;

mod __internal {
  extern crate proc_macro;

  pub mod prelude {
    pub use super::proc_macro::TokenStream;
  }
}

use __internal::prelude::*;

#[proc_macro]
pub fn sample(input: TokenStream) -> TokenStream {
  input
}
";

const ERROR_RS: &str = "\
use crate::__internal::prelude::*;

pub struct Error;
pub struct Report;
pub struct Result;
pub fn emit() {}
";

const MODULE_RS: &str = "\
pub mod __internal {
  pub mod prelude {}
}

pub mod prelude {
  use super::__internal::prelude::*;

  pub fn operation() {}
}
";

fn rustdoc_json(scratch: &Path, entry: &Path) -> Result<PathBuf> {
  let out_dir = scratch.join("doc");
  let argv = vec![
    "rustdoc".to_owned(),
    "--edition".to_owned(),
    "2024".to_owned(),
    "--crate-type".to_owned(),
    "proc-macro".to_owned(),
    "--crate-name".to_owned(),
    "proc_macro_fixture".to_owned(),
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
  Ok(out_dir.join("proc_macro_fixture.json"))
}

fn run_checker(root: &Path, bin: &str, json: &Path) -> Result<common::Captured> {
  run(
    &cargo_bin_argv(root, bin, &[json.to_string_lossy().into_owned()]),
    &[],
    &[],
  )
}

fn expect_pass(root: &Path, bin: &str, json: &Path) -> Result<()> {
  let captured = run_checker(root, bin, json)?;
  if captured.status != 0 {
    return Err(
      format!(
        "{bin} rejected the proc-macro fixture:\nstdout:\n{}\nstderr:\n{}",
        captured.stdout, captured.stderr
      )
      .into(),
    );
  }
  Ok(())
}

fn append_text(path: &Path, addition: &str) -> Result<()> {
  let mut text = fs::read_to_string(path)?;
  text.push_str(addition);
  write_text(path, &text)
}

fn run_all() -> Result<()> {
  let root = repo_root();
  let scratch = temp_root("check-rust-proc-macro-")?;
  let outcome = run_scenarios(&root, &scratch);
  let _ = fs::remove_dir_all(&scratch);
  outcome
}

fn run_scenarios(root: &Path, scratch: &Path) -> Result<()> {
  create_dir_all(scratch)?;
  let lib = scratch.join("lib.rs");
  write_text(&lib, LIB_RS)?;
  write_text(&scratch.join("error.rs"), ERROR_RS)?;
  write_text(&scratch.join("module.rs"), MODULE_RS)?;

  let json = rustdoc_json(scratch, &lib)?;
  for bin in [
    "check-rust-entry-points",
    "check-error-exports",
    "check-rust-public-prelude",
  ] {
    expect_pass(root, bin, &json)?;
  }

  // The required root macro is allowed; unrelated root logic is not.
  append_text(&lib, "\nfn accidental_root_logic() {}\n")?;
  let json = rustdoc_json(scratch, &lib)?;
  let captured = run_checker(root, "check-rust-entry-points", &json)?;
  if captured.status == 0 {
    return Err("Expected unrelated root logic in a proc-macro crate to be rejected".into());
  }
  assert_contains(
    &captured.stderr,
    "accidental_root_logic",
    "proc-macro root logic diagnostics",
  )?;

  // A direct dependency import in lib.rs is not entry-point wiring.
  append_text(&lib, "\nuse std::fmt::Debug;\n")?;
  let json = rustdoc_json(scratch, &lib)?;
  let captured = run_checker(root, "check-rust-public-prelude", &json)?;
  if captured.status == 0 {
    return Err("Expected a direct dependency import in lib.rs to be rejected".into());
  }
  assert_contains(
    &captured.stderr,
    "imports std::fmt::Debug directly",
    "proc-macro import diagnostics",
  )
}

fn main() -> ExitCode {
  finish(run_all())
}
