//! Check public skills for private companion disclosures.
//!
//! Thin CLI over `content::companions`, which owns the check logic and its
//! parity with the retired `build/check-skill-companion-bodies.py`.

use std::{
  env,
  io,
  process::ExitCode,
};

fn main() -> ExitCode {
  content::companions::run(env::args_os().skip(1), &mut io::stdout(), &mut io::stderr())
}
