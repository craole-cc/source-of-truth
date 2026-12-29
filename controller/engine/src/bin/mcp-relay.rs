//! Standalone `mcp-relay` entry: runs the generated MCP launcher relay.

use std::{
  path::PathBuf,
  process::ExitCode,
};

fn main() -> ExitCode {
  let launcher = std::env::args_os()
    .skip(1)
    .find(|argument| !matches!(argument.to_str(), Some("--mcp-relay" | "mcp-relay")))
    .map(PathBuf::from);
  launcher.map_or_else(
    || {
      eprintln!("usage: mcp-relay [--mcp-relay] <launcher-file>");
      ExitCode::from(2)
    },
    |launcher| ExitCode::from(u8::try_from(engine::app::mcp_relay_main(&launcher).cast_unsigned() & 0xff).unwrap_or(1)),
  )
}
