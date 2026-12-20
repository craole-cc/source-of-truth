//! Validate skill bundles and their sidecars.
//!
//! Thin CLI over `content::bundles`, keeping the three modes and the plain
//! output contract of `build/validate-skill-bundles.py` (still present until
//! its public-session payload retires in Phase 3).

use std::{
  env,
  io,
  process::ExitCode,
};

fn main() -> ExitCode {
  content::bundles::run(env::args_os().skip(1), &mut io::stdout(), &mut io::stderr())
}
