//! Standalone `public-session-helper` entry: the broker namespace-handoff
//! half of the public session launch.

use std::process::ExitCode;

fn main() -> ExitCode {
  let args: Vec<String> = std::env::args().skip(1).collect();
  let status = engine::app::helper_main(&args);
  ExitCode::from(u8::try_from(status.cast_unsigned() & 0xff).unwrap_or(1))
}
