//! `token` subcommands: mint, list, and revoke §4.1 bearer tokens.

use {
  super::arguments::TokenAction,
  crate::__internal::prelude::*,
  api::{
    Scopes,
    tokens::{
      TokenStore,
      format_timestamp,
    },
  },
};

/// Run a `token` subcommand against the store beside the config file.
///
/// # Errors
///
/// Returns an error when the config location cannot be resolved, the
/// store cannot be read or written, a `--scope` value is outside the
/// §4.1 grammar, or the id passed to `revoke` names no stored token.
pub(super) fn run(action: TokenAction, config: Option<&Path>) -> Report<()> {
  let path = configuration::tokens_path(config).ok_or_else(|| miette!("set APP_CONFIG or APP_CONFIG_HOME"))?;
  let store = TokenStore::at(path);
  match action {
    TokenAction::Create { name, scope } => {
      let scopes = match scope {
        Some(text) => text.parse::<Scopes>().map_err(|error| miette!("{error}"))?,
        None => Scopes::anonymous(),
      };
      let label = scopes.to_string();
      let minted = store.mint(&name, scopes).map_err(|error| miette!("{error}"))?;
      info!("minted token {} ({name}, {label})", minted.id);
      // stdout carries the credential and nothing else (§4.1): scripts
      // capture it directly, metadata travels on stderr via `info!`.
      println!("{}", minted.opaque);
    }
    TokenAction::List => {
      let records = store.list().map_err(|error| miette!("{error}"))?;
      for record in &records {
        let created = format_timestamp(record.created);
        let last_used = record.last_used.map_or_else(|| "never".to_owned(), format_timestamp);
        println!(
          "{:<16}  {:<24}  {:<56}  {:<19}  {}",
          record.id, record.name, record.scopes, created, last_used
        );
      }
      if records.is_empty() {
        info!("no tokens");
      }
    }
    TokenAction::Revoke { id } => {
      if !store.revoke(&id).map_err(|error| miette!("{error}"))? {
        return Err(miette!("no token with id {id}"));
      }
      info!("revoked token {id}");
    }
  }
  Ok(())
}
