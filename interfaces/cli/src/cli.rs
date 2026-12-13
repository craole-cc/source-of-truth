//! Command-line argument handling and application dispatch.

use crate::{
  __internal::prelude::*,
  setup,
};

#[derive(Clone, Debug, PartialEq, Eq)]
enum Command {
  Run,
  Stop,
  Restart,
  Setup {
    seed: Option<bool>,
  },
  Seed,
  OpenBot {
    install: bool,
  },
  #[cfg(target_os = "linux")]
  PublicBroker {
    config: PathBuf,
  },
  MaterializeSkill {
    name: String,
    launcher: PathBuf,
    destination: PathBuf,
    refresh: bool,
  },
  MaterializeOwnerSkill {
    name: String,
    visibility: OwnerSkillVisibility,
    launcher: PathBuf,
    destination: PathBuf,
    refresh: bool,
  },
  Open {
    restart: bool,
    browser: bool,
    headless: bool,
    tailscale: bool,
  },
  Help,
}

fn parse(arguments: impl IntoIterator<Item = String>) -> Result<(Command, Option<PathBuf>)> {
  let mut input = arguments.into_iter();
  let mut config = None;
  let mut remaining = Vec::new();
  while let Some(argument) = input.next() {
    if argument == "-c" || argument == "--config" {
      if config.is_some() {
        return Err(Error::DuplicateConfig);
      }
      config = Some(PathBuf::from(input.next().ok_or(Error::MissingPath { argument })?));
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
          _ => return Err(Error::InvalidOpenArguments),
        }
      }
      if browser && headless {
        return Err(Error::ConflictingOpenModes);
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
        _ => return Err(Error::InvalidSetupArguments),
      };
      if arguments.next().is_some() {
        return Err(Error::InvalidSetupArguments);
      }
      Ok(Command::Setup { seed })
    }
    Some("--seed") if arguments.next().is_none() => Ok(Command::Seed),
    Some("--openbot") => parse_openbot_action(arguments, config.is_some()),
    #[cfg(target_os = "linux")]
    Some("--public-broker") => {
      let config = arguments.next().ok_or(Error::MissingPublicBrokerConfig)?;
      if arguments.next().is_some() {
        return Err(Error::InvalidPublicBrokerArguments);
      }
      Ok(Command::PublicBroker {
        config: PathBuf::from(config),
      })
    }
    Some("--materialize-skill") => {
      let name = arguments.next().ok_or(Error::MissingSkillName)?;
      let mut launcher = None;
      let mut destination = None;
      let mut refresh = false;
      while let Some(argument) = arguments.next() {
        match argument.as_str() {
          "--launcher" if launcher.is_none() => {
            let Some(value) = arguments.next() else {
              return Err(Error::MissingPath { argument });
            };
            launcher = Some(PathBuf::from(value));
          }
          "--destination" if destination.is_none() => {
            let Some(value) = arguments.next() else {
              return Err(Error::MissingPath { argument });
            };
            destination = Some(PathBuf::from(value));
          }
          "--refresh" if !refresh => refresh = true,
          _ => {
            return Err(Error::InvalidMaterializationArguments);
          }
        }
      }
      Ok(Command::MaterializeSkill {
        name,
        launcher: launcher.ok_or(Error::MissingLauncher)?,
        destination: destination.ok_or(Error::MissingDestination)?,
        refresh,
      })
    }
    Some("--materialize-owner-skill") => parse_owner_skill_materialization(arguments),
    Some("--help" | "-h") => Ok(Command::Help),
    Some(other) => Err(Error::UnknownOption {
      option: other.to_owned(),
    }),
    None => Ok(Command::Run),
  }?;
  #[cfg(target_os = "linux")]
  if matches!(&command, Command::PublicBroker { .. }) && config.is_some() {
    return Err(Error::InvalidPublicBrokerArguments);
  }
  Ok((command, config))
}

fn parse_openbot_action(mut arguments: impl Iterator<Item = String>, has_config: bool) -> Result<Command> {
  let install = match arguments.next().as_deref() {
    Some("grant") => true,
    Some("revoke") => false,
    _ => return Err(Error::InvalidOpenBotArguments),
  };
  if arguments.next().is_some() || has_config {
    return Err(Error::InvalidOpenBotArguments);
  }
  Ok(Command::OpenBot { install })
}

fn parse_owner_skill_materialization(mut arguments: impl Iterator<Item = String>) -> Result<Command> {
  let name = arguments.next().ok_or(Error::MissingOwnerSkillName)?;
  let mut visibility = None;
  let mut launcher = None;
  let mut destination = None;
  let mut refresh = false;
  while let Some(argument) = arguments.next() {
    match argument.as_str() {
      "--visibility" if visibility.is_none() => {
        let Some(value) = arguments.next() else {
          return Err(Error::MissingPath { argument });
        };
        visibility = Some(match value.as_str() {
          "internal" => OwnerSkillVisibility::Internal,
          "private" => OwnerSkillVisibility::Private,
          _ => return Err(Error::InvalidOwnerSkillVisibility),
        });
      }
      "--launcher" if launcher.is_none() => {
        let Some(value) = arguments.next() else {
          return Err(Error::MissingPath { argument });
        };
        launcher = Some(PathBuf::from(value));
      }
      "--destination" if destination.is_none() => {
        let Some(value) = arguments.next() else {
          return Err(Error::MissingPath { argument });
        };
        destination = Some(PathBuf::from(value));
      }
      "--refresh" if !refresh => refresh = true,
      _ => return Err(Error::InvalidOwnerMaterializationArguments),
    }
  }
  Ok(Command::MaterializeOwnerSkill {
    name,
    visibility: visibility.ok_or(Error::MissingOwnerSkillVisibility)?,
    launcher: launcher.ok_or(Error::MissingOwnerLauncher)?,
    destination: destination.ok_or(Error::MissingOwnerDestination)?,
    refresh,
  })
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
        "Usage: cargo run -- [-c <file> | --config <file>] [--setup [--seed | --no-seed] | --seed | --openbot grant|revoke | --open [--restart] [--browser | --headless] [--tailscale] | --restart | --stop | --materialize-skill <name> --launcher <path> --destination <new-directory> [--refresh] | --materialize-owner-skill <name> --visibility <internal|private> --launcher <path> --destination <new-directory> [--refresh] | --public-broker <config.json> | --help]"
      );
    }
    Command::Stop => {
      controller_app_stop().await?;
      println!("Stopped Source of Truth");
    }
    Command::Run => {
      setup::setup_missing_vault(config.as_deref(), true).await?;
      if let Some(path) = config.as_deref() {
        run_with_config(path, false).await?;
      } else {
        controller_app_run().await?;
      }
    }
    Command::Restart => {
      setup::setup_missing_vault(config.as_deref(), true).await?;
      if let Some(path) = config.as_deref() {
        run_with_config(path, true).await?;
      } else {
        controller_app_restart().await?;
      }
    }
    Command::Setup { seed } => setup::setup_command(config.as_deref(), seed).await?,
    Command::OpenBot { install } => {
      let outcome = set_openbot_access(install).await.map_err(|error| miette!("{error}"))?;
      println!("{outcome}");
    }
    Command::Seed => {
      let root = controller_workspace_root()?;
      let path = selected_vault_path(&root, config.as_deref())?;
      let (added, skipped) = seed_starter_vault(&path).map_err(|error| miette!("{error}"))?;
      println!("Starter entries: {added} added, {skipped} skipped.");
      eprintln!("Vault validation has not run: the available validator requires Python.");
    }
    #[cfg(target_os = "linux")]
    Command::PublicBroker { config } => crate::public_broker::serve(&config).await?,
    Command::MaterializeSkill {
      name,
      launcher,
      destination,
      refresh,
    } => {
      let path = controller_materialize_skill_bundle_with_refresh(&launcher, &name, &destination, refresh).await?;
      println!("Materialized {name} to {}", path.display());
    }
    Command::MaterializeOwnerSkill {
      name,
      visibility,
      launcher,
      destination,
      refresh,
    } => {
      let path =
        controller_materialize_owner_skill_bundle_with_refresh(&launcher, visibility, &name, &destination, refresh)
          .await?;
      let visibility_label = match visibility {
        OwnerSkillVisibility::Internal => "internal",
        OwnerSkillVisibility::Private => "private",
      };
      println!("Materialized {visibility_label} skill {name} to {}", path.display());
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
        open_with_config(path, restart, mode, tailscale).await?;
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
  fn parses_openbot_access_actions() {
    let args = |values: &[&str]| parse(values.iter().map(|value| (*value).to_owned()));
    assert!(matches!(
      args(&["--openbot", "grant"]),
      Ok((Command::OpenBot { install: true }, None))
    ));
    assert!(matches!(
      args(&["--openbot", "revoke"]),
      Ok((Command::OpenBot { install: false }, None))
    ));
    assert!(matches!(args(&["--openbot"]), Err(Error::InvalidOpenBotArguments)));
    assert!(matches!(
      args(&["--openbot", "grant", "extra"]),
      Err(Error::InvalidOpenBotArguments)
    ));
    assert!(matches!(
      args(&["--config", "a", "--openbot", "grant"]),
      Err(Error::InvalidOpenBotArguments)
    ));
  }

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
          tailscale: false
        }
      );
      assert_eq!(config.as_deref(), Some(Path::new("custom.toml")));
    }
  }

  #[test]
  fn rejects_missing_or_repeated_config() {
    assert!(parse(std::iter::once(String::from("-c"))).is_err());
    assert!(parse(["-c", "a", "--config", "b"].into_iter().map(String::from)).is_err());
  }

  #[test]
  fn argument_failures_keep_their_specific_kind_and_context() {
    let parse_args = |values: &[&str]| parse(values.iter().map(|value| (*value).to_owned()));
    assert!(matches!(parse_args(&["-c"]), Err(Error::MissingPath { argument }) if argument == "-c"));
    assert!(matches!(
      parse_args(&["-c", "a", "-c", "b"]),
      Err(Error::DuplicateConfig)
    ));
    assert!(matches!(
      parse_args(&["--open", "--browser", "--headless"]),
      Err(Error::ConflictingOpenModes)
    ));
    assert!(matches!(parse_args(&["--unknown"]), Err(Error::UnknownOption { option }) if option == "--unknown"));
  }

  #[test]
  fn error_paths_share_the_same_type() {
    let error: crate::CliError = crate::error::Error::DuplicateConfig;
    let result: crate::prelude::CliResult<()> = Err(error);
    assert!(matches!(
      result,
      Err(crate::__internal::prelude::Error::DuplicateConfig)
    ));
  }

  #[cfg(target_os = "linux")]
  #[test]
  fn public_broker_requires_one_config_path() {
    let args = |values: &[&str]| parse(values.iter().map(|value| (*value).to_owned()));
    assert!(matches!(
      args(&["--public-broker", "/tmp/public.json"]),
      Ok((Command::PublicBroker { .. }, None))
    ));
    assert!(matches!(
      args(&["--public-broker"]),
      Err(Error::MissingPublicBrokerConfig)
    ));
    assert!(matches!(
      args(&["--public-broker", "a", "b"]),
      Err(Error::InvalidPublicBrokerArguments)
    ));
    assert!(matches!(
      args(&["--config", "a", "--public-broker", "b"]),
      Err(Error::InvalidPublicBrokerArguments)
    ));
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
        refresh: false,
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

  #[test]
  fn parses_public_skill_materialization_with_refresh() {
    let (command, _config) = parse(
      [
        "--materialize-skill",
        "check-email",
        "--launcher",
        "/state/mcp-client",
        "--destination",
        "/tmp/skills/check-email",
        "--refresh",
      ]
      .into_iter()
      .map(String::from),
    )
    .unwrap();
    assert!(matches!(command, Command::MaterializeSkill { refresh: true, .. }));
  }

  #[test]
  fn parses_owner_skill_materialization_arguments() {
    for (visibility, expected) in [
      ("internal", OwnerSkillVisibility::Internal),
      ("private", OwnerSkillVisibility::Private),
    ] {
      let (command, config) = parse(
        [
          "--materialize-owner-skill",
          "staff-guide",
          "--visibility",
          visibility,
          "--launcher",
          "/state/mcp-client",
          "--destination",
          "/tmp/skills/staff-guide",
        ]
        .into_iter()
        .map(String::from),
      )
      .unwrap();
      assert_eq!(
        command,
        Command::MaterializeOwnerSkill {
          name: "staff-guide".into(),
          visibility: expected,
          launcher: "/state/mcp-client".into(),
          destination: "/tmp/skills/staff-guide".into(),
          refresh: false,
        }
      );
      assert_eq!(config, None);
    }
  }

  #[test]
  fn owner_materialization_requires_valid_visibility_and_paths() {
    let args = |values: &[&str]| parse(values.iter().map(|value| (*value).to_owned()));
    assert!(matches!(
      args(&["--materialize-owner-skill"]),
      Err(Error::MissingOwnerSkillName)
    ));
    assert!(matches!(
      args(&[
        "--materialize-owner-skill",
        "staff-guide",
        "--launcher",
        "x",
        "--destination",
        "y"
      ]),
      Err(Error::MissingOwnerSkillVisibility)
    ));
    assert!(matches!(
      args(&[
        "--materialize-owner-skill",
        "staff-guide",
        "--visibility",
        "public",
        "--launcher",
        "x",
        "--destination",
        "y"
      ]),
      Err(Error::InvalidOwnerSkillVisibility)
    ));
    assert!(matches!(
      args(&[
        "--materialize-owner-skill",
        "staff-guide",
        "--visibility",
        "private",
        "--launcher",
        "x"
      ]),
      Err(Error::MissingOwnerDestination)
    ));
    assert!(
      args(&[
        "--materialize-owner-skill",
        "staff-guide",
        "--visibility",
        "private",
        "--launcher",
        "x",
        "--destination",
        "y",
        "--visibility",
        "internal",
      ])
      .is_err()
    );
  }
}
