//! `agent` subcommands: register, list, and revoke §8 agent identities.

use {
  super::arguments::AgentAction,
  crate::__internal::prelude::*,
  api::{
    Visibility,
    agents::{
      AgentMode,
      AgentStore,
    },
    tokens::format_timestamp,
  },
};

/// The lowercase spelling of a visibility band.
const fn visibility_word(visibility: Visibility) -> &'static str {
  match visibility {
    Visibility::Private => "private",
    Visibility::Internal => "internal",
    Visibility::Public => "public",
  }
}

/// Run an `agent` subcommand against the store beside the config file.
///
/// # Errors
/// Returns an error when the config location cannot be resolved, a
/// store cannot be read or written, the mode or a scope is invalid,
/// or the id passed to `revoke` names no stored agent.
pub(super) fn run(action: AgentAction, config: Option<&Path>) -> Report<()> {
  let agents_path = configuration::agents_path(config).ok_or_else(|| miette!("set APP_CONFIG or APP_CONFIG_HOME"))?;
  let agents = AgentStore::at(agents_path);
  match action {
    AgentAction::Create {
      name,
      mode,
      visibility,
      area,
    } => {
      let mode = AgentMode::parse(&mode)
        .ok_or_else(|| miette!("unknown mode `{mode}` (expected read-only, propose-only, or policy-merge)"))?;
      let mut visibilities = Vec::new();
      for part in visibility.split(',') {
        let part = part.trim();
        if part.is_empty() {
          continue;
        }
        visibilities.push(Visibility::try_parse(part).map_err(|error| miette!("{error}"))?);
      }
      let areas: Vec<String> = area
        .split(',')
        .map(str::trim)
        .filter(|part| !part.is_empty())
        .map(ToOwned::to_owned)
        .collect();
      let minted = agents
        .create(&name, mode, visibilities, areas)
        .map_err(|error| miette!("{error}"))?;
      info!(
        "created {} agent {} — store the secret now; it is shown once",
        minted.mode.label(),
        minted.name
      );
      // stdout carries the one-time secret and nothing else.
      println!("secret: {}", minted.secret_opaque);
    }
    AgentAction::List => {
      let records = agents.list().map_err(|error| miette!("{error}"))?;
      for record in &records {
        println!(
          "{:<16}  {:<16}  {:<12}  {:<24}  {:<16}  created {:<19}  {}",
          record.id,
          record.name,
          record.mode.label(),
          record
            .visibilities
            .iter()
            .map(|visibility| visibility_word(*visibility))
            .collect::<Vec<_>>()
            .join(","),
          record.areas.join(","),
          format_timestamp(record.created),
          if record.revoked { "revoked" } else { "active" }
        );
      }
      if records.is_empty() {
        info!("no agents");
      }
    }
    AgentAction::Revoke { id } => {
      if agents.revoke(&id).map_err(|error| miette!("{error}"))? {
        info!("revoked agent {id}");
      } else {
        return Err(miette!("no agent with id {id}"));
      }
    }
  }
  Ok(())
}
