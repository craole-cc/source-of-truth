//! Check the public names exported by a crate's error module.
#[path = "check_error_exports/checker.rs"]
mod checker;
#[path = "check_error_exports/error.rs"]
mod error;

mod __internal {
  pub mod prelude {
    #[cfg(test)]
    pub use std::process::id as process_id;
    pub(crate) use {
      crate::error::{
        Error,
        Result,
      },
      serde_json::{
        self,
        Value,
        json,
      },
      std::{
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
