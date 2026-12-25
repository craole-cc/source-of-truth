//! Standalone `public-verifier` entry: the Git-backed public archive
//! verifier, reading its optional entry/batch body from standard input.

use std::process::ExitCode;

fn main() -> ExitCode {
  let args: Vec<String> = std::env::args().skip(1).collect();
  let status = engine::app::verifier_main(&args);
  ExitCode::from(status as u8)
}
