//! `invite` subcommands: create, list, and revoke §5.2 collaborator invites.

use {
  super::arguments::InviteAction,
  crate::__internal::prelude::*,
  api::{
    Role,
    invites::InviteStore,
    sessions::SessionStore,
    tokens::{
      TokenStore,
      format_timestamp,
    },
  },
};

/// Run an `invite` subcommand against the stores beside the config file.
///
/// # Errors
/// Returns an error when the config location cannot be resolved, a store
/// cannot be read or written, the role or duration is invalid, or the id
/// passed to `revoke` names no stored invite.
#[allow(clippy::too_many_lines)]
pub(super) fn run(action: InviteAction, config: Option<&Path>) -> Report<()> {
  let invites_path = configuration::invites_path(config).ok_or_else(|| miette!("set APP_CONFIG or APP_CONFIG_HOME"))?;
  let invites = InviteStore::at(invites_path);
  match action {
    InviteAction::Create {
      label,
      role,
      duration,
      base_url,
    } => {
      let role = parse_role(&role)?;
      let expires = parse_duration(&duration)?;
      let minted = invites
        .create(label, role, expires)
        .map_err(|error| miette!("{error}"))?;
      info!(
        "created {} invite {} ({})",
        role_name(role),
        minted.id,
        expires.map_or_else(
          || "never expires".to_owned(),
          |at| format!("expires {}", format_timestamp(at))
        )
      );
      // stdout carries the link and nothing else: scripts capture it
      // directly (optionally already prefixed with --base-url).
      let base = base_url.unwrap_or_default();
      println!("{base}/vault/invite?invite={}", minted.opaque);
    }
    InviteAction::List => {
      let records = invites.list().map_err(|error| miette!("{error}"))?;
      let credentials = configuration::credentials_path(config).map(api::credentials::CredentialStore::at);
      for record in &records {
        let created = format_timestamp(record.created);
        let expires = record.expires.map_or_else(|| "never".to_owned(), format_timestamp);
        let email = credentials
          .as_ref()
          .and_then(|store| store.email_for_invite(&record.id));
        let state = record.redeemed_at.map_or_else(
          || "awaiting acceptance".to_owned(),
          |at| {
            let base = format!(
              "redeemed {} · {} session(s) · token {}",
              format_timestamp(at),
              record.session_ids.len(),
              record.token_id.as_deref().unwrap_or("-")
            );
            match email {
              Some(email) => format!("{base} · sign-in {email}"),
              None => base,
            }
          },
        );
        println!(
          "{:<16}  {:<16}  {:<7}  created {:<19}  expires {:<19}  {}",
          record.id,
          record.label.as_deref().unwrap_or("-"),
          role_name(record.role),
          created,
          expires,
          state
        );
      }
      if records.is_empty() {
        info!("no invites");
      }
      let sessions_path =
        configuration::sessions_path(config).ok_or_else(|| miette!("set APP_CONFIG or APP_CONFIG_HOME"))?;
      let sessions = SessionStore::at(sessions_path)
        .list()
        .map_err(|error| miette!("{error}"))?;
      if !sessions.is_empty() {
        println!("collaborator sessions:");
        for record in &sessions {
          let last_used = record.last_used.map_or_else(|| "never".to_owned(), format_timestamp);
          println!(
            "{:<16}  invite {:<16}  {:<7}  created {:<19}  last used {}",
            record.id,
            record.invite_id,
            role_name(record.role),
            format_timestamp(record.created),
            last_used
          );
        }
      }
    }
    InviteAction::Revoke { id } => {
      let Some(record) = invites.revoke(&id).map_err(|error| miette!("{error}"))? else {
        return Err(miette!("no invite with id {id}"));
      };
      let sessions_path =
        configuration::sessions_path(config).ok_or_else(|| miette!("set APP_CONFIG or APP_CONFIG_HOME"))?;
      let killed_sessions = SessionStore::at(sessions_path)
        .revoke_by_invite(&record.id)
        .map_err(|error| miette!("{error}"))?;
      let grants_path =
        configuration::grants_path(config).ok_or_else(|| miette!("set APP_CONFIG or APP_CONFIG_HOME"))?;
      let killed_grants = api::grants::GrantStore::at(grants_path)
        .revoke_by_subject(&record.id)
        .map_err(|error| miette!("{error}"))?;
      let killed_token = match &record.token_id {
        Some(token_id) => {
          let tokens_path =
            configuration::tokens_path(config).ok_or_else(|| miette!("set APP_CONFIG or APP_CONFIG_HOME"))?;
          TokenStore::at(tokens_path)
            .revoke(token_id)
            .map_err(|error| miette!("{error}"))?
        }
        None => false,
      };
      info!(
        "revoked invite {id} ({killed_sessions} session(s) killed{})",
        if killed_token { ", token revoked" } else { "" }
      );
      if killed_grants > 0 {
        info!("revoked {killed_grants} grant(s) with the invite");
      }
      let credentials_path =
        configuration::credentials_path(config).ok_or_else(|| miette!("set APP_CONFIG or APP_CONFIG_HOME"))?;
      let killed_credentials = api::credentials::CredentialStore::at(credentials_path)
        .revoke_by_invite(&record.id)
        .map_err(|error| miette!("{error}"))?;
      if killed_credentials > 0 {
        info!("revoked the invite's sign-in password");
      }
    }
  }
  Ok(())
}

fn parse_role(text: &str) -> Report<Role> {
  match text {
    "viewer" => Ok(Role::Viewer),
    "editor" => Ok(Role::Editor),
    _ => Err(miette!("unknown role `{text}` (expected viewer or editor)")),
  }
}

const fn role_name(role: Role) -> &'static str {
  match role {
    Role::Viewer => "viewer",
    Role::Editor => "editor",
    Role::Owner => "owner",
  }
}

/// `7d`, `24h`, or `never` → the Unix expiry to store, if any.
fn parse_duration(text: &str) -> Report<Option<u64>> {
  if text == "never" {
    return Ok(None);
  }
  let invalid = || miette!("invalid duration `{text}` (expected e.g. 7d, 24h, or never)");
  let (digits, multiplier) = if let Some(days) = text.strip_suffix('d') {
    (days, 86_400_u64)
  } else if let Some(hours) = text.strip_suffix('h') {
    (hours, 3_600)
  } else {
    return Err(invalid());
  };
  let value: u64 = digits.parse().map_err(|_| invalid())?;
  if value == 0 {
    return Err(invalid());
  }
  let seconds = value.checked_mul(multiplier).ok_or_else(invalid)?;
  Ok(Some(now_unix().saturating_add(seconds)))
}

fn now_unix() -> u64 {
  std::time::SystemTime::now()
    .duration_since(std::time::UNIX_EPOCH)
    .map_or(0, |elapsed| elapsed.as_secs())
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn durations_parse_to_expiries() {
    let now = now_unix();
    assert_eq!(parse_duration("never").expect("never"), None);
    let day = parse_duration("1d").expect("1d").expect("expiry");
    assert!((day - now) >= 86_400 - 5 && (day - now) <= 86_400 + 5, "{day} vs {now}");
    let hours = parse_duration("24h").expect("24h").expect("expiry");
    assert!(
      (hours - now) >= 86_400 - 5 && (hours - now) <= 86_400 + 5,
      "{hours} vs {now}"
    );
    assert!(parse_duration("week").is_err());
    assert!(parse_duration("0d").is_err());
    assert!(parse_duration("").is_err());
    assert!(parse_duration("1x").is_err());
  }

  #[test]
  fn roles_parse_fail_closed() {
    assert_eq!(parse_role("viewer").expect("viewer"), Role::Viewer);
    assert_eq!(parse_role("editor").expect("editor"), Role::Editor);
    assert!(parse_role("owner").is_err());
    assert!(parse_role("admin").is_err());
  }
}
