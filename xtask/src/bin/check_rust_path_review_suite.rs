//! Scenario suite for Clippy path diagnostics: Rust port of the
//! former `tests/check-rust-path-review.sh`. A fixture crate whose
//! implementation types flow through the internal prelude must pass
//! `-D clippy::absolute_paths`; qualifying one return type with an
//! absolute path must be reported.
#[allow(dead_code)]
#[path = "suite_support/common.rs"]
mod common;

use {
  common::{
    Result,
    assert_contains,
    create_dir_all,
    finish,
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

const CARGO_TOML: &str = "\
[package]
name = \"path-review-fixture\"
version = \"0.1.0\"
edition = \"2024\"
";

const LIB_RS: &str = "\
pub mod __internal {
    pub mod prelude {
        pub use std::fmt::{Display, Formatter, Result as FmtResult};
    }
}
pub mod subject;
";

const SUBJECT_RS: &str = "\
pub mod prelude {
    pub use crate::__internal::prelude::*;
}
use crate::__internal::prelude::*;
pub struct Value;
impl Display for Value {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult { write!(f, \"value\") }
}
";

fn clippy(scratch: &Path) -> Result<common::Captured> {
  let config = scratch.join("config");
  let config_value = config.to_string_lossy().into_owned();
  let argv = vec![
    "cargo".to_owned(),
    "clippy".to_owned(),
    "--manifest-path".to_owned(),
    scratch.join("Cargo.toml").to_string_lossy().into_owned(),
    "--offline".to_owned(),
    "--lib".to_owned(),
    "--".to_owned(),
    "-D".to_owned(),
    "clippy::absolute_paths".to_owned(),
  ];
  run(&argv, &[("CLIPPY_CONF_DIR", &config_value)], &[])
}

fn run_all() -> Result<()> {
  let scratch = temp_root("check-rust-path-review-")?;
  let outcome = run_scenario(&scratch);
  let _ = fs::remove_dir_all(&scratch);
  outcome
}

fn run_scenario(scratch: &Path) -> Result<()> {
  let src = scratch.join("src");
  let config = scratch.join("config");
  create_dir_all(&src)?;
  create_dir_all(&config)?;
  write_text(&scratch.join("Cargo.toml"), CARGO_TOML)?;
  write_text(
    &config.join("clippy.toml"),
    "absolute-paths-allowed-crates = [\"crate\"]\n",
  )?;
  write_text(&src.join("lib.rs"), LIB_RS)?;
  let subject = src.join("subject.rs");
  write_text(&subject, SUBJECT_RS)?;

  let captured = clippy(scratch)?;
  if captured.status != 0 {
    return Err(
      format!(
        "clippy rejected the prelude-wired fixture:\nstdout:\n{}\nstderr:\n{}",
        captured.stdout, captured.stderr
      )
      .into(),
    );
  }

  // Qualify the return type absolutely: the lint must now fire.
  let original = fs::read_to_string(&subject)?;
  let needle = "-> FmtResult";
  if !original.contains(needle) {
    return Err(format!("fixture subject.rs lost its return type: {original}").into());
  }
  write_text(&subject, &original.replace(needle, "-> Result<(), std::fmt::Error>"))?;
  let captured = clippy(scratch)?;
  if captured.status == 0 {
    return Err("Expected a qualified implementation type to be reported".into());
  }
  let combined = format!("{}{}", captured.stdout, captured.stderr);
  assert_contains(&combined, "std::fmt::Error", "clippy absolute-path diagnostics")
}

fn main() -> ExitCode {
  finish(run_all())
}
