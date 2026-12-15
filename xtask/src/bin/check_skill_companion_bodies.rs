//! Check public skills for private companion disclosures.
//! Not wired into validation yet: descriptor limits and CLI parity still require full fixture coverage.
#[path = "check_skill_companion_bodies/checker.rs"]
mod checker;
#[path = "check_skill_companion_bodies/error.rs"]
mod error;
#[path = "check_skill_companion_bodies/matcher.rs"]
mod matcher;
mod __internal {
  pub mod prelude {
    pub use {
      crate::{
        error::{
          Error,
          Result,
        },
        matcher::{
          Match,
          Matcher,
          normalize_private,
        },
      },
      rustix::fs::{
        AtFlags,
        Dir,
        FileType,
        Mode,
        OFlags,
        openat,
        statat,
      },
      std::{
        collections::HashMap,
        env,
        fs::{
          self,
          File,
          OpenOptions,
        },
        io::{
          self,
          BufRead,
          BufReader,
          Read,
          Write,
        },
        os::unix::{
          ffi::OsStrExt,
          fs::OpenOptionsExt,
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
  // Validator consumes exact plain output and status rather than a miette Report.
  checker::run(env::args_os().skip(1), &mut io::stdout(), &mut io::stderr())
}
