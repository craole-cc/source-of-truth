//! Standalone `public-session-supervisor` entry: bounded process transport
//! for the unrouted public-session helper.

use std::process::ExitCode;

fn main() -> ExitCode {
  let args: Vec<String> = std::env::args().skip(1).collect();
  let status = engine::app::supervisor_main(&args);
  ExitCode::from(u8::try_from(status.cast_unsigned() & 0xff).unwrap_or(1))
}
