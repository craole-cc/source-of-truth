//! `mcp` subcommands: install and verify §4.2 client connections.

use {
  super::arguments::McpAction,
  crate::__internal::prelude::*,
  api::Scopes,
  web_shared::content::{
    ClientSnippets,
    ConnectClient,
    ConnectClientPhase,
    client_snippets,
  },
};

/// §4.1 default grant set for an installed tool connection.
const TOOL_SCOPES: &str = "read:public,read:internal,write:internal";

/// The client ids accepted by `mcp install` and `mcp verify`.
const CLIENT_IDS: &str = "openbot, codex, pi, hermes, copilot, vscode";

/// Run an `mcp` subcommand against the selected project (§4.2).
///
/// # Errors
/// Returns an error for an unknown client, an unresolvable project root or
/// launcher, a `--scope` value outside the §4.1 grammar, a failed mint, or a
/// configuration that could not be written or verified.
pub(super) fn run(action: McpAction, config: Option<&Path>) -> Report<()> {
  match action {
    McpAction::Install {
      client,
      token,
      scope,
      print,
    } => install(client, token, scope, print, config),
    McpAction::Verify { client } => verify(&client),
  }
}

fn parse_client(value: &str) -> Report<ConnectClient> {
  ConnectClient::from_id(value).ok_or_else(|| miette!("unknown client `{value}`; expected one of: {CLIENT_IDS}"))
}

fn project_root() -> Report<PathBuf> {
  configuration::workspace_root().map_err(|error| miette!("{error}"))
}

fn install(
  client: Option<String>,
  token: Option<String>,
  scope: Option<String>,
  print: bool,
  config: Option<&Path>,
) -> Report<()> {
  let root = project_root()?;
  // The launcher is absent while the app is idle; snippets then show the
  // same "start the app first" placeholder the Connect page renders.
  let launcher = engine::app::stable_mcp_launcher(&root).ok();
  let launcher_text = launcher.as_ref().map(|path| path.to_string_lossy().into_owned());
  if print {
    if let Some(value) = client {
      let client = parse_client(&value)?;
      return print_snippets(client, launcher_text.as_deref());
    }
    print_all_snippets(launcher_text.as_deref());
    return Ok(());
  }
  let value = client.ok_or_else(|| miette!("specify a client to install, or pass --print to show the snippets"))?;
  let client = parse_client(&value)?;
  let launcher = engine::app::stable_mcp_launcher(&root).map_err(|error| miette!("{error}"))?;
  let credential = if let Some(opaque) = token {
    engine::app::InstallCredential::Provided(opaque)
  } else {
    let scopes = match scope {
      Some(text) => text.parse::<Scopes>().map_err(|error| miette!("{error}"))?,
      None => TOOL_SCOPES.parse::<Scopes>().map_err(|error| miette!("{error}"))?,
    };
    let path = configuration::tokens_path(config).ok_or_else(|| miette!("set APP_CONFIG or APP_CONFIG_HOME"))?;
    engine::app::InstallCredential::Mint {
      tokens_path: path,
      scopes,
    }
  };
  // The mint happens inside `client_action`, after its phase checks, so a
  // refused install never revokes a token a client is already using.
  let message =
    engine::app::client_action(&root, Some(&launcher), client, true, credential).map_err(|error| miette!("{error}"))?;
  info!("{message}");
  Ok(())
}

fn verify(value: &str) -> Report<()> {
  let client = parse_client(value)?;
  let root = project_root()?;
  let launcher = engine::app::stable_mcp_launcher(&root).ok();
  let status = engine::app::client_status(&root, launcher.as_deref(), client);
  if status.phase == ConnectClientPhase::Installed {
    info!("{value} is connected ({})", status.config_path);
    Ok(())
  } else {
    Err(miette!("{}", status.detail))
  }
}

fn print_snippets(client: ConnectClient, launcher: Option<&str>) -> Report<()> {
  let snippets = client_snippets(launcher);
  match client {
    ConnectClient::OpenBot => return Err(miette!("OpenBot is managed by the vault service.")),
    ConnectClient::Codex => println!("{}", snippets.codex),
    ConnectClient::Pi => println!("{}", snippets.pi),
    ConnectClient::Hermes => {
      println!("{}", snippets.hermes);
      println!(
        "\n# or, when Home Manager owns the config:\n{}",
        snippets.hermes_home_manager
      );
    }
    ConnectClient::Copilot => println!("{}", snippets.copilot),
    ConnectClient::Vscode => println!("{}", snippets.vscode),
  }
  Ok(())
}

fn print_all_snippets(launcher: Option<&str>) {
  let ClientSnippets {
    codex,
    pi,
    hermes,
    hermes_home_manager,
    copilot,
    vscode,
  } = client_snippets(launcher);
  println!("# codex\n{codex}\n");
  println!("# pi\n{pi}\n");
  println!("# hermes\n{hermes}\n");
  println!("# hermes (home-manager)\n{hermes_home_manager}\n");
  println!("# copilot\n{copilot}\n");
  println!("# vscode (workspace .mcp.json)\n{vscode}");
}
