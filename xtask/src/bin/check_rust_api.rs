//! Run rustdoc API checks for every workspace library.
#[path = "check_rust_api/driver.rs"]
mod driver;
#[path = "check_rust_api/error.rs"]
mod error;

mod __internal {
  pub mod prelude {
    #[cfg(test)]
    pub use serde_json::json;
    pub use {
      crate::error::{
        Error,
        Result,
      },
      serde_json::{
        self,
        Value,
      },
      std::{
        collections::HashSet,
        fs,
        io::{
          self,
          Write,
        },
        path::{
          Path,
          PathBuf,
        },
        process::{
          Command,
          ExitCode,
        },
        result::Result as StdResult,
      },
    };
  }
}
use crate::__internal::prelude::*;
fn main() -> ExitCode {
  // This command's caller consumes its status and plain diagnostics, not a miette report.
  driver::run(&mut io::stdout(), &mut io::stderr())
}
