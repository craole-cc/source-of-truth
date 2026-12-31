//! `grant` subcommands: per-entry/per-visibility collaborator grants (§6).

use {
  super::arguments::GrantAction,
  crate::__internal::prelude::*,
  api::{
    Visibility,
    grants::{
      Access,
      GrantStore,
      GrantTarget,
    },
    tokens::format_timestamp,
  },
};

/// Run a `grant` subcommand against the stores beside the config file.
///
/// # Errors
/// Returns an error when the config location cannot be resolved, a
/// store cannot be read or written, the target/access/visibility is
/// invalid, or the id passed to `revoke` names no stored grant.
pub(super) fn run(action: GrantAction, config: Option<&Path>) -> Report<()> {
  let grants_path = configuration::grants_path(config).ok_or_else(|| miette!("set APP_CONFIG or APP_CONFIG_HOME"))?;
  let grants = GrantStore::at(grants_path);
  match action {
    GrantAction::Add {
      subject,
      entry,
      visibility,
      access,
    } => {
      if subject.trim().is_empty() {
        return Err(miette!("--subject must name an invite id"));
      }
      let access = parse_access(&access)?;
      let target = match (entry, visibility) {
        (Some(path), None) if !path.trim().is_empty() => GrantTarget::Entry(path),
        (None, Some(band)) => GrantTarget::Visibility(parse_visibility(&band)?),
        _ => return Err(miette!("give exactly one of --entry or --visibility")),
      };
      let record = grants
        .grant(&subject, target, access)
        .map_err(|error| miette!("{error}"))?;
      info!(
        "granted {} {} on {} (subject {})",
        record.access.label(),
        target_name(&record.target),
        record.id,
        record.subject
      );
    }
    GrantAction::List => {
      let records = grants.list().map_err(|error| miette!("{error}"))?;
      for record in &records {
        println!(
          "{:<16}  {:<16}  {:<5}  {:<32}  created {}",
          record.id,
          record.subject,
          record.access.label(),
          target_name(&record.target),
          format_timestamp(record.created)
        );
      }
      if records.is_empty() {
        info!("no grants");
      }
    }
    GrantAction::Revoke { id } => {
      if !grants.revoke(&id).map_err(|error| miette!("{error}"))? {
        return Err(miette!("no grant with id {id}"));
      }
      info!("revoked grant {id}");
    }
  }
  Ok(())
}

fn target_name(target: &GrantTarget) -> String {
  match target {
    GrantTarget::Entry(id) => {
      let mut name = String::from("entry ");
      name.push_str(id);
      name
    }
    GrantTarget::Visibility(band) => {
      let mut name = String::from(band.as_str());
      name.push_str(" band");
      name
    }
  }
}

fn parse_access(text: &str) -> Report<Access> {
  Access::parse_label(text).ok_or_else(|| miette!("unknown access `{text}` (expected read or write)"))
}

fn parse_visibility(text: &str) -> Report<Visibility> {
  Visibility::try_parse(text)
    .map_err(|_| miette!("unknown visibility `{text}` (expected public, internal, or private)"))
}

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn access_and_visibility_parse_fail_closed() {
    assert_eq!(parse_access("read").expect("read"), Access::Read);
    assert_eq!(parse_access("write").expect("write"), Access::Write);
    assert!(parse_access("admin").is_err());
    assert!(parse_access("").is_err());
    assert_eq!(parse_visibility("private").expect("private"), Visibility::Private);
    assert!(parse_visibility("friends").is_err());
  }
}
