//! Command execution.

use {
  super::arguments::{
    Command,
    OpenBotAction,
    parse,
  },
  crate::__internal::prelude::*,
};

/// Install a compact stderr subscriber for user-facing status messages.
///
/// Ignores failure so an already-installed global subscriber is left alone.
fn init_tracing() {
  let _ = tracing_subscriber::fmt()
    .with_max_level(Level::INFO)
    .with_writer(stderr)
    .with_target(false)
    .without_time()
    .try_init();
}

/// Parse and execute the unified application's command-line arguments.
///
/// Invalid arguments and `--help` are reported by clap, which exits the process.
///
/// # Errors
/// Returns an error for a failed lifecycle operation.
#[allow(clippy::too_many_lines)] // command dispatch; one arm per command
pub async fn main() -> Report<()> {
  let (command, config) = parse(args().skip(1)).unwrap_or_else(|error| error.exit());
  init_tracing();
  match command {
    None => {
      setup::setup_missing_vault(config.as_deref(), true).await?;
      if let Some(path) = config.as_deref() {
        run_with_config(path, false).await?;
      } else {
        engine_app_run().await?;
      }
    }
    Some(Command::Stop) => {
      engine_app_stop().await?;
      info!("Stopped {}", configuration::APP_NAME);
    }
    Some(Command::Restart) => {
      setup::setup_missing_vault(config.as_deref(), true).await?;
      if let Some(path) = config.as_deref() {
        run_with_config(path, true).await?;
      } else {
        engine_app_restart().await?;
      }
    }
    Some(Command::Setup { seed, no_seed }) => {
      let seed = seed.then_some(true).or_else(|| no_seed.then_some(false));
      setup::setup_command(config.as_deref(), seed).await?;
    }
    Some(Command::OpenBot { action }) => {
      let outcome = set_openbot_access(action == OpenBotAction::Grant).await?;
      println!("{outcome}");
    }
    Some(Command::Seed) => {
      let root = engine_workspace_root()?;
      let path = engine_selected_vault_path(&root, config.as_deref())?;
      let (added, skipped) = engine_seed_starter_vault(&path)?;
      info!("Starter entries: {added} added, {skipped} skipped.");
      warn!("Vault validation has not run.");
    }
    #[cfg(target_os = "linux")]
    Some(Command::PublicBroker { path }) => crate::public_broker::serve(&path).await?,
    #[cfg(target_os = "linux")]
    Some(Command::McpRelay { path }) => {
      std::process::exit(engine::app::mcp_relay_main(&path));
    }
    #[cfg(target_os = "linux")]
    Some(Command::PublicVerifier { argv }) => {
      std::process::exit(engine::app::verifier_main(&argv));
    }
    #[cfg(target_os = "linux")]
    Some(Command::PublicSessionSupervisor { argv }) => {
      std::process::exit(engine::app::supervisor_main(&argv));
    }
    #[cfg(target_os = "linux")]
    Some(Command::PublicSessionHelper { argv }) => {
      std::process::exit(engine::app::helper_main(&argv));
    }
    #[cfg(target_os = "linux")]
    Some(Command::PublicSessionPreparation { argv }) => {
      let mut routed = Vec::with_capacity(argv.len() + 1);
      routed.push(engine::app::PREPARATION_ROUTE.to_owned());
      routed.extend(argv);
      std::process::exit(engine::app::preparation_main(&routed));
    }
    Some(Command::MaterializeSkill { name, target }) => {
      let path =
        engine_materialize_skill_bundle_with_refresh(&target.launcher, &name, &target.destination, target.refresh)
          .await?;
      info!("Materialized {name} to {}", path.display());
    }
    Some(Command::MaterializeOwnerSkill {
      name,
      visibility,
      target,
    }) => {
      let visibility = EngineOwnerSkillVisibility::from(visibility);
      let path = engine_materialize_owner_skill_bundle_with_refresh(
        &target.launcher,
        visibility,
        &name,
        &target.destination,
        target.refresh,
      )
      .await?;
      let visibility_label = match visibility {
        EngineOwnerSkillVisibility::Internal => "internal",
        EngineOwnerSkillVisibility::Private => "private",
      };
      info!("Materialized {visibility_label} skill {name} to {}", path.display());
    }
    Some(Command::Open {
      restart,
      browser,
      headless,
      tailscale,
      create_vault_url,
    }) => {
      // A website deep link hands its choices to the engine's one-shot
      // setup prefill and goes straight to the browser, never a terminal prompt.
      let from_deep_link = create_vault_url.as_deref().is_some_and(setup::apply_create_vault_url);
      let browser = browser || from_deep_link;
      setup::setup_missing_vault(config.as_deref(), !headless && !from_deep_link).await?;
      let mode = if headless {
        EngineOpenMode::Headless
      } else if browser {
        EngineOpenMode::Browser
      } else {
        EngineOpenMode::Reuse
      };
      if let Some(path) = config.as_deref() {
        open_with_config(path, restart, mode, tailscale).await?;
      } else if browser {
        engine_app_open_with_browser(restart, tailscale).await?;
      } else if headless {
        engine_app_open_headless(restart, tailscale).await?;
      } else {
        engine_app_open(restart, tailscale).await?;
      }
    }
    Some(Command::Token { action }) => super::token::run(action, config.as_deref())?,
    Some(Command::Invite { action }) => super::invite::run(action, config.as_deref())?,
    Some(Command::Agent { action }) => super::agent::run(action, config.as_deref())?,
    Some(Command::Proposal { action }) => super::proposal::run(action, config.as_deref())?,
    Some(Command::Grant { action }) => super::grant::run(action, config.as_deref())?,
    Some(Command::Audit { action }) => super::audit::run(action, config.as_deref())?,
    Some(Command::Mcp { action }) => super::mcp::run(action, config.as_deref())?,
  }
  Ok(())
}
