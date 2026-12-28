//! Standalone `mcp-relay` entry: runs the generated MCP launcher relay.

use std::{
  path::PathBuf,
  process::ExitCode,
};

fn main() -> ExitCode {
  let launcher = std::env::args_os()
    .skip(1)
    .find(|argument| !matches!(argument.to_str(), Some("--mcp-relay") | Some("mcp-relay")))
    .map(PathBuf::from);
  match launcher {
    Some(launcher) => ExitCode::from(engine::app::mcp_relay_main(&launcher) as u8),
    None => {
      eprintln!("usage: mcp-relay [--mcp-relay] <launcher-file>");
      ExitCode::from(2)
    }
  }
}
