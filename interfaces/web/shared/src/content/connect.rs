// §4.2 configuration snippets — one implementation shared by the Connect
// page and `cli mcp install --print`. (Included into `content`, so no `//!`.)

use crate::__internal::prelude::*;
use configuration::{
  MCP_SERVER_JSON_ID,
  MCP_SERVER_TOML_ID,
};

/// The setup snippet for each client configuration surface (§4.2).
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ClientSnippets {
  /// Codex `config.toml` fragment under `mcp_servers`.
  pub codex: String,
  /// Pi user config fragment (portable `mcpServers`, no `type`).
  pub pi: String,
  /// Hermes YAML fragment under `mcp_servers`.
  pub hermes: String,
  /// Home Manager Nix fragment under `settings.mcp_servers`.
  pub hermes_home_manager: String,
  /// Copilot global config fragment (portable `mcpServers` with `type`).
  pub copilot: String,
  /// Workspace-root `.mcp.json` fragment (same portable shape as Copilot).
  pub vscode: String,
}

/// Render the §4.2 snippets for `command`, the stable stdio launcher.
///
/// `None` renders the "start the app first" placeholder. Snippets carry the
/// command and arguments only: the `{ENV_PREFIX}_TOKEN` credential is written
/// by the installer and never printed into a shareable snippet.
#[must_use]
pub fn client_snippets(command: Option<&str>) -> ClientSnippets {
  let json_command = command
    .map(serde_json::to_string)
    .transpose()
    .unwrap_or(None)
    .unwrap_or_else(|| "\"<start Vault Search first>\"".into());
  let toml_command = command.map_or_else(|| "\"<start Vault Search first>\"".into(), toml_string);
  let codex = format!("[mcp_servers.{MCP_SERVER_TOML_ID}]\ncommand = {toml_command}\nargs = []");
  let pi = format!(
    "{{\n  \"mcpServers\": {{\n    \"{MCP_SERVER_JSON_ID}\": {{\n      \"command\": {json_command},\n      \"args\": []\n    }}\n  }}\n}}"
  );
  let hermes = format!("mcp_servers:\n  {MCP_SERVER_JSON_ID}:\n    command: {json_command}\n    args: []");
  let nix_command = command.map_or_else(|| nix_string("<start Vault Search first>"), nix_string);
  let hermes_home_manager =
    format!("settings.mcp_servers.\"{MCP_SERVER_JSON_ID}\" = {{\n  command = {nix_command};\n  args = [];\n}};");
  let copilot = format!(
    "{{\n  \"mcpServers\": {{\n    \"{MCP_SERVER_JSON_ID}\": {{\n      \"type\": \"stdio\",\n      \"command\": {json_command},\n      \"args\": []\n    }}\n  }}\n}}"
  );
  // The workspace `.mcp.json` uses the same portable `mcpServers` shape as the Copilot user file.
  let vscode = copilot.clone();
  ClientSnippets {
    codex,
    pi,
    hermes,
    hermes_home_manager,
    copilot,
    vscode,
  }
}

fn toml_string(value: &str) -> String {
  format!(
    "\"{}\"",
    value.replace('\\', "\\\\").replace('"', "\\\"").replace('\n', "\\n")
  )
}

fn nix_string(value: &str) -> String {
  let mut escaped = String::with_capacity(value.len() + 2);
  escaped.push('"');
  let mut characters = value.chars().peekable();
  while let Some(character) = characters.next() {
    match character {
      '\\' => escaped.push_str("\\\\"),
      '"' => escaped.push_str("\\\""),
      '\n' => escaped.push_str("\\n"),
      '\r' => escaped.push_str("\\r"),
      '\t' => escaped.push_str("\\t"),
      '$' if characters.peek() == Some(&'{') => escaped.push_str("\\$"),
      other => escaped.push(other),
    }
  }
  escaped.push('"');
  escaped
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn snippets_place_the_launcher_in_every_surface() {
    let launcher = "/state/mcp-client";
    let snippets = client_snippets(Some(launcher));
    assert!(snippets.codex.contains(&format!("command = \"{launcher}\"")));
    assert!(
      snippets
        .codex
        .starts_with(&format!("[mcp_servers.{MCP_SERVER_TOML_ID}]"))
    );
    assert!(snippets.pi.contains(launcher));
    assert!(snippets.hermes.contains(launcher));
    assert!(snippets.hermes_home_manager.contains(launcher));
    assert!(snippets.copilot.contains(launcher));
    assert!(snippets.copilot.contains("\"type\": \"stdio\""));
    assert_eq!(snippets.vscode, snippets.copilot);
    // Secrets stay out of shareable snippets (§4.2: the installer injects the token).
    for snippet in [&snippets.codex, &snippets.pi, &snippets.hermes, &snippets.copilot] {
      assert!(!snippet.contains("env"), "{snippet}");
      assert!(!snippet.contains("TOKEN"), "{snippet}");
    }
  }

  #[test]
  fn snippets_fall_back_to_the_placeholder_when_the_app_is_not_running() {
    let snippets = client_snippets(None);
    assert!(snippets.codex.contains("<start Vault Search first>"));
    assert!(snippets.pi.contains("<start Vault Search first>"));
    assert!(snippets.vscode.contains("<start Vault Search first>"));
  }

  #[test]
  fn nix_string_escapes_interpolation() {
    // `$` is only escaped before `{` (Nix interpolation), not before a plain letter.
    assert_eq!(nix_string("a${b}"), "\"a\\${b}\"");
    assert_eq!(nix_string("cost $5"), "\"cost $5\"");
    assert_eq!(nix_string("say \"hi\""), "\"say \\\"hi\\\"\"");
  }
}
