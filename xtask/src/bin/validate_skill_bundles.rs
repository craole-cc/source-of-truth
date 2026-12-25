//! Validate skill bundles and their sidecars.
//!
//! Thin CLI over `content::bundles`, keeping the three modes and the plain
//! output contract of the retired `build/validate-skill-bundles.py`, which has
//! been deleted; the public-session payload is prepared in-process.

use std::{
  env,
  io,
  process::ExitCode,
};

fn main() -> ExitCode {
  content::bundles::run(env::args_os().skip(1), &mut io::stdout(), &mut io::stderr())
}
