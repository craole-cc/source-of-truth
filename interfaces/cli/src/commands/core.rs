//! Command execution.

use {
  super::arguments::{
    Command,
    parse,
  },
  crate::__internal::prelude::*,
};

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
      let outcome = set_openbot_access(install).await?;
      println!("{outcome}");
    }
    Command::Seed => {
      let root = controller_workspace_root()?;
      let path = controller_selected_vault_path(&root, config.as_deref())?;
      let (added, skipped) = controller_seed_starter_vault(&path)?;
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
        ControllerOwnerSkillVisibility::Internal => "internal",
        ControllerOwnerSkillVisibility::Private => "private",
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
        ControllerOpenMode::Headless
      } else if browser {
        ControllerOpenMode::Browser
      } else {
        ControllerOpenMode::Reuse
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
