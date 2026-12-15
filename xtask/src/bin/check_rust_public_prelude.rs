//! Check public prelude wiring in rustdoc JSON.
#[path = "check_rust_public_prelude/checker.rs"]
mod checker;
#[path = "check_rust_public_prelude/error.rs"]
mod error;

mod __internal {
  pub mod prelude {
    #[cfg(test)]
    pub use serde_json::json;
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
        collections::{
          BTreeMap,
          HashSet,
        },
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
        sync::OnceLock,
      },
    };
  }
}
use crate::__internal::prelude::*;

fn main() -> ExitCode {
  // The caller requires plain stderr and exit codes 1 and 2, rather than a miette report.
  checker::run(env::args_os().skip(1), &mut io::stderr())
}
