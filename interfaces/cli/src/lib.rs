pub mod __internal {
  pub mod prelude {
    pub use {
      dirs::home_dir,
      miette::miette,
      sot_controller::prelude::{
        ControllerOpenMode as OpenMode,
        ControllerVaultAdoptionPreview as VaultAdoptionPreview,
        ControllerVaultSetupOutcome as VaultSetupOutcome,
        ControllerVaultSetupRequest as VaultSetupRequest,
        ControllerVaultSetupSource as VaultSetupSource,
        ControllerVaultSetupState as VaultSetupState,
        Report,
        controller_app_open,
        controller_app_open_headless,
        controller_app_open_with_browser,
        controller_app_restart,
        controller_app_run,
        controller_app_stop,
        controller_materialize_skill_bundle,
        controller_normalize_vault_setup_path as normalize_vault_setup_path,
        controller_preview_vault_adoption as preview_vault_adoption,
        controller_preview_vault_adoption_with_snapshot as preview_vault_adoption_with_snapshot,
        controller_probe_vault_setup as probe_vault_setup,
        controller_save_vault_config_with_seed as save_vault_config_with_seed,
        controller_seed_starter_vault as seed_starter_vault,
        controller_selected_vault_path as selected_vault_path,
        controller_setup_vault as setup_vault,
        controller_validate_vault_config_name as validate_vault_config_name,
        controller_validate_vault_config_outside as validate_vault_config_outside,
        controller_vault_seed_default as vault_seed_default,
        controller_workspace_root,
      },
      std::{
        env::args,
        io::{
          IsTerminal,
          Write,
          stdin,
          stdout,
        },
        path::{
          Path,
          PathBuf,
        },
      },
    };
  }
}

use crate::__internal::prelude::*;
mod setup;

#[derive(Clone, Debug, PartialEq, Eq)]
enum Command {
  Run,
  Stop,
  Restart,
  Setup {
    seed: Option<bool>,
  },
  Seed,
  MaterializeSkill {
    name: String,
    launcher: PathBuf,
    destination: PathBuf,
  },
  Open {
    restart: bool,
    browser: bool,
    headless: bool,
    tailscale: bool,
  },
  Help,
}

fn parse(arguments: impl IntoIterator<Item = String>) -> Report<(Command, Option<PathBuf>)> {
  let mut input = arguments.into_iter();
  let mut config = None;
  let mut remaining = Vec::new();
  while let Some(argument) = input.next() {
    if argument == "-c" || argument == "--config" {
      if config.is_some() {
        return Err(miette!("config may only be specified once"));
      }
      config = Some(PathBuf::from(
        input.next().ok_or_else(|| miette!("{argument} requires a path"))?,
      ));
    } else {
      remaining.push(argument);
    }
  }
  let mut arguments = remaining.into_iter();
  let command = match arguments.next().as_deref() {
    Some("--stop") => Ok(Command::Stop),
    Some("--open") => {
      let mut restart = false;
      let mut browser = false;
      let mut headless = false;
      let mut tailscale = false;
      for argument in arguments {
        match argument.as_str() {
          "--restart" if !restart => restart = true,
          "--browser" if !browser => browser = true,
          "--headless" if !headless => headless = true,
          "--tailscale" if !tailscale => tailscale = true,
          _ => {
            return Err(miette!(
              "usage: --open [--restart] [--browser | --headless] [--tailscale]"
            ));
          }
        }
      }
      if browser && headless {
        return Err(miette!("--browser and --headless cannot be combined"));
      }
      Ok(Command::Open {
        restart,
        browser,
        headless,
        tailscale,
      })
    }
    Some("--restart") => Ok(Command::Restart),
    Some("--setup") => {
      let seed = match arguments.next().as_deref() {
        None => None,
        Some("--seed") => Some(true),
        Some("--no-seed") => Some(false),
        _ => return Err(miette!("usage: --setup [--seed | --no-seed]")),
      };
      if arguments.next().is_some() {
        return Err(miette!("usage: --setup [--seed | --no-seed]"));
      }
      Ok(Command::Setup { seed })
    }
    Some("--seed") if arguments.next().is_none() => Ok(Command::Seed),
    Some("--materialize-skill") => {
      let name = arguments
        .next()
        .ok_or_else(|| miette!("--materialize-skill requires a name"))?;
      let mut launcher = None;
      let mut destination = None;
      while let Some(argument) = arguments.next() {
        let value = arguments.next().ok_or_else(|| miette!("{argument} requires a path"))?;
        match argument.as_str() {
          "--launcher" if launcher.is_none() => launcher = Some(PathBuf::from(value)),
          "--destination" if destination.is_none() => destination = Some(PathBuf::from(value)),
          _ => {
            return Err(miette!(
              "usage: --materialize-skill <name> --launcher <path> --destination <new-directory>"
            ));
          }
        }
      }
      Ok(Command::MaterializeSkill {
        name,
        launcher: launcher.ok_or_else(|| miette!("--materialize-skill requires --launcher"))?,
        destination: destination.ok_or_else(|| miette!("--materialize-skill requires --destination"))?,
      })
    }
    Some("--help" | "-h") => Ok(Command::Help),
    Some(other) => Err(miette!("unknown option: {other}")),
    None => Ok(Command::Run),
  }?;
  Ok((command, config))
}

/// Parse and execute the unified application's command-line arguments.
///
/// # Errors
/// Returns an error for an unknown argument or a failed lifecycle operation.
pub async fn main() -> Report<()> {
  let (command, config) = parse(args().skip(1))?;
  match command {
    Command::Help => {
      println!(
        "Usage: cargo run -- [-c <file> | --config <file>] [--setup [--seed | --no-seed] | --seed | --open [--restart] [--browser | --headless] [--tailscale] | --restart | --stop | --materialize-skill <name> --launcher <path> --destination <new-directory> | --help]"
      );
    }
    Command::Stop => {
      controller_app_stop().await?;
      println!("Stopped Source of Truth");
    }
    Command::Run => {
      setup::setup_missing_vault(config.as_deref(), true).await?;
      if let Some(path) = config.as_deref() {
        sot_controller::app::run_with_config(path, false).await?;
      } else {
        controller_app_run().await?;
      }
    }
    Command::Restart => {
      setup::setup_missing_vault(config.as_deref(), true).await?;
      if let Some(path) = config.as_deref() {
        sot_controller::app::run_with_config(path, true).await?;
      } else {
        controller_app_restart().await?;
      }
    }
    Command::Setup { seed } => setup::setup_command(config.as_deref(), seed).await?,
    Command::Seed => {
      let root = controller_workspace_root()?;
      let path = selected_vault_path(&root, config.as_deref())?;
      let (added, skipped) = seed_starter_vault(&path).map_err(|error| miette!("{error}"))?;
      println!("Starter entries: {added} added, {skipped} skipped.");
      eprintln!("Vault validation has not run: the available validator requires Python.");
    }
    Command::MaterializeSkill {
      name,
      launcher,
      destination,
    } => {
      let path = controller_materialize_skill_bundle(&launcher, &name, &destination).await?;
      println!("Materialized {name} to {}", path.display());
    }
    Command::Open {
      restart,
      browser,
      headless,
      tailscale,
    } => {
      setup::setup_missing_vault(config.as_deref(), !headless).await?;
      let mode = if headless {
        OpenMode::Headless
      } else if browser {
        OpenMode::Browser
      } else {
        OpenMode::Reuse
      };
      if let Some(path) = config.as_deref() {
        sot_controller::app::open_with_config(path, restart, mode, tailscale).await?;
      } else if browser {
        controller_app_open_with_browser(restart, tailscale).await?;
      } else if headless {
        controller_app_open_headless(restart, tailscale).await?;
      } else {
        controller_app_open(restart, tailscale).await?;
      }
    }
  }
  Ok(())
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn parses_seed_options_and_rejects_conflicts() {
    for (args, expected) in [
      (vec!["--seed"], Command::Seed),
      (vec!["--setup", "--seed"], Command::Setup { seed: Some(true) }),
      (vec!["--setup", "--no-seed"], Command::Setup { seed: Some(false) }),
      (vec!["--setup"], Command::Setup { seed: None }),
    ] {
      assert_eq!(parse(args.into_iter().map(String::from)).unwrap().0, expected);
    }
    assert!(parse(["--setup", "--seed", "--no-seed"].into_iter().map(String::from)).is_err());
  }

  #[test]
  fn accepts_config_before_or_after_command() {
    for args in [
      vec!["-c", "custom.toml", "--open", "--headless"],
      vec!["--open", "--config", "custom.toml", "--headless"],
    ] {
      let (command, config) = parse(args.into_iter().map(String::from)).unwrap();
      assert_eq!(
        command,
        Command::Open {
          restart: false,
          browser: false,
          headless: true,
          tailscale: false,
        }
      );
      assert_eq!(config.as_deref(), Some(Path::new("custom.toml")));
    }
  }

  #[test]
  fn parses_tailscale_with_headless() {
    let (command, config) = parse(["--open", "--headless", "--tailscale"].into_iter().map(String::from)).unwrap();
    assert_eq!(
      command,
      Command::Open {
        restart: false,
        browser: false,
        headless: true,
        tailscale: true,
      }
    );
    assert_eq!(config, None);
  }

  #[test]
  fn rejects_missing_or_repeated_config() {
    assert!(parse(std::iter::once(String::from("-c"))).is_err());
    assert!(parse(["-c", "a", "--config", "b"].into_iter().map(String::from)).is_err());
  }

  #[test]
  fn parses_public_skill_materialization_arguments() {
    let (command, config) = parse(
      [
        "--materialize-skill",
        "check-email",
        "--launcher",
        "/state/mcp-client",
        "--destination",
        "/tmp/skills/check-email",
      ]
      .into_iter()
      .map(String::from),
    )
    .unwrap();
    assert_eq!(
      command,
      Command::MaterializeSkill {
        name: "check-email".into(),
        launcher: "/state/mcp-client".into(),
        destination: "/tmp/skills/check-email".into(),
      }
    );
    assert_eq!(config, None);
  }

  #[test]
  fn materialization_requires_both_paths_and_rejects_extra_arguments() {
    for args in [
      vec!["--materialize-skill", "check-email"],
      vec!["--materialize-skill", "check-email", "--launcher", "/state/mcp-client"],
      vec![
        "--materialize-skill",
        "check-email",
        "--launcher",
        "/state/mcp-client",
        "--destination",
        "/tmp/skills/check-email",
        "extra",
      ],
    ] {
      assert!(parse(args.into_iter().map(String::from)).is_err());
    }
  }
}
