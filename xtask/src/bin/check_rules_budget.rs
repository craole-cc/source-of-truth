//! Bound the byte and token budgets of always-on rules.
#[path = "check_rules_budget/checker.rs"]
mod checker;
#[path = "check_rules_budget/error.rs"]
mod error;
mod __internal {
  pub mod prelude {
    pub use {
      crate::error::{
        Error,
        Result,
      },
      base64::{
        Engine,
        engine::general_purpose::STANDARD,
      },
      clap::Parser,
      rustc_hash::FxHashMap,
      sha2::{
        Digest,
        Sha256,
      },
      std::{
        env,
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
      tiktoken_rs::{
        CoreBPE,
        O200K_BASE_PAT_STR,
      },
    };
  }
}
use crate::__internal::prelude::*;
fn main() -> ExitCode {
  // The shell caller consumes plain diagnostics and exit status, rather than a miette report.
  checker::run(&mut io::stdout(), &mut io::stderr())
}
