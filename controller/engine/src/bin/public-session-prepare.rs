//! Standalone `public-session-prepare` entry: the bounded preparation
//! pipeline for one verified public archive.

use std::process::ExitCode;

fn main() -> ExitCode {
  let args: Vec<String> = std::env::args().skip(1).collect();
  let status = engine::app::preparation_main(&args);
  ExitCode::from(status as u8)
}
