//! Check Rust entry-point wiring in rustdoc JSON.
#[path = "check_rust_entry_points/checker.rs"]
mod checker;
#[path = "check_rust_entry_points/error.rs"]
mod error;

mod __internal {
  pub mod prelude {
    #[cfg(test)]
    pub use serde_json::json;
    #[cfg(test)]
    pub use std::process::id as process_id;
    pub(crate) use {
      crate::error::{
        Error,
        Result,
      },
      regex::Regex,
      serde_json::{
        self,
        Value,
      },
      std::{
        collections::BTreeMap,
        env,
        ffi::OsString,
        fs,
        io::{
          self,
          Write,
        },
        path::{
          Path,
          PathBuf,
        },
        process::ExitCode,
        result::Result as StdResult,
      },
    };
  }
}

use crate::__internal::prelude::*;

fn main() -> ExitCode {
  // The legacy caller depends on plain stderr and distinct exit codes 1 and 2;
  // a miette report handler would change that machine-readable contract.
  checker::run(env::args_os().skip(1), &mut io::stderr())
}
