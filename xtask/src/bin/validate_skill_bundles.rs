//! Validate skill bundles and their sidecars.
// The registered modules are the scanner's foundation; main() stays a
// fail-closed stub until the CLI lands, so they are not referenced yet.
#[allow(dead_code)]
#[path = "validate_skill_bundles/error.rs"]
mod error;
#[allow(dead_code)]
#[path = "validate_skill_bundles/frontmatter.rs"]
mod frontmatter;

// The json, url, patterns and path modules under validate_skill_bundles/ are
// unfinished work for the next session: they are not registered here yet
// because their case-by-case parity tests still fail. See the migration notes.

mod __internal {
  pub mod prelude {
    pub use {
      crate::error::{
        Error,
        Result,
      },
      std::{
        collections::BTreeMap,
        result::Result as StdResult,
      },
    };
  }
}

fn main() -> std::process::ExitCode {
  // Fail closed until the CLI and scanner are implemented.
  std::process::ExitCode::from(2)
}
