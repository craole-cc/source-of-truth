//! Standalone `public-session-prepare` entry: the bounded preparation
//! pipeline for one verified public archive.

use std::process::ExitCode;

fn main() -> ExitCode {
  let args: Vec<String> = std::env::args().skip(1).collect();
  let status = engine::app::preparation_main(&args);
  ExitCode::from(u8::try_from(status.cast_unsigned() & 0xff).unwrap_or(1))
}
