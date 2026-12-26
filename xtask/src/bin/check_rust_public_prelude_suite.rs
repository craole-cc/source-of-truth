//! Scenario suite for `check-rust-public-prelude`: Rust port of the
//! former `tests/check-rust-public-prelude.sh`. Generates rustdoc JSON
//! for a synthetic crate whose public prelude re-exports through a
//! private `__internal` module, and requires the checker to accept it.
#[allow(dead_code)]
#[path = "suite_support/common.rs"]
mod common;

use {
  common::{
    Result,
    cargo_bin_argv,
    cargo_test_bin_argv,
    create_dir_all,
    finish,
    repo_root,
    run_checked,
    temp_root,
    write_text,
  },
  std::{
    fs,
    process::ExitCode,
  },
};

const CHECKER: &str = "check-rust-public-prelude";

const LIB_RS: &str = "\
pub mod error {
    pub struct Error;
    pub struct Report;
    pub type Result<T> = std::result::Result<T, Error>;
}
pub mod __internal {
    pub mod prelude {
        pub use std::string::String;
    }
}
pub mod ports;
pub mod prelude {
    pub use crate::ports::prelude::*;
}
pub use error::{Error, Report, Result};
pub use ports::parse_port;
pub use prelude::*;
";

const PORTS_RS: &str = "\
use {
    std::fmt::Debug,
    crate::__internal::prelude::*,
};

pub fn parse_port(input: String) -> String {
    input
}

pub mod prelude {
    pub use super::parse_port as ports_parse_port;
}
";

fn run_all() -> Result<()> {
  let root = repo_root();
  run_checked(
    &cargo_test_bin_argv(&root, CHECKER),
    &[],
    &[],
    "check-rust-public-prelude unit tests",
  )?;
  let scratch = temp_root("check-rust-public-prelude-")?;
  let outcome = run_scenario(&root, &scratch);
  let _ = fs::remove_dir_all(&scratch);
  outcome
}

fn run_scenario(root: &std::path::Path, scratch: &std::path::Path) -> Result<()> {
  let src = scratch.join("src");
  create_dir_all(&src)?;
  write_text(&src.join("lib.rs"), LIB_RS)?;
  write_text(&src.join("ports.rs"), PORTS_RS)?;
  let rustdoc_argv = vec![
    "rustdoc".to_owned(),
    "--edition".to_owned(),
    "2024".to_owned(),
    "--crate-name".to_owned(),
    "prelude_smoke".to_owned(),
    "-Z".to_owned(),
    "unstable-options".to_owned(),
    "--output-format".to_owned(),
    "json".to_owned(),
    "--document-private-items".to_owned(),
    "-o".to_owned(),
    scratch.to_string_lossy().into_owned(),
    src.join("lib.rs").to_string_lossy().into_owned(),
  ];
  run_checked(&rustdoc_argv, &[], &[], "rustdoc JSON generation")?;
  let json = scratch.join("prelude_smoke.json");
  run_checked(
    &cargo_bin_argv(root, CHECKER, &[json.to_string_lossy().into_owned()]),
    &[],
    &[],
    "check-rust-public-prelude scenario",
  )?;
  Ok(())
}

fn main() -> ExitCode {
  finish(run_all())
}
