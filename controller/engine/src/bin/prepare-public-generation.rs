//! Standalone `prepare-public-generation` entry: stage and verify a public
//! Git generation without starting `Basic Memory`.

use std::process::ExitCode;

fn main() -> ExitCode {
  let args: Vec<String> = std::env::args().skip(1).collect();
  let status = engine::app::prepare_public_generation_main(&args);
  ExitCode::from(u8::try_from(status.cast_unsigned() & 0xff).unwrap_or(1))
}
