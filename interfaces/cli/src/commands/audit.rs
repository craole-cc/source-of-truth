//! `audit` subcommands: read the append-only audit trail (§6).

use {
  super::arguments::AuditAction,
  crate::__internal::prelude::*,
  api::{
    audit::AuditLog,
    tokens::format_timestamp,
  },
};

/// Run an `audit` subcommand against the log beside the config file.
///
/// # Errors
/// Returns an error when the config location cannot be resolved.
pub(super) fn run(action: AuditAction, config: Option<&Path>) -> Report<()> {
  let audit_path = configuration::audit_path(config).ok_or_else(|| miette!("set APP_CONFIG or APP_CONFIG_HOME"))?;
  let log = AuditLog::at(audit_path);
  match action {
    AuditAction::List { subject, limit } => {
      let mut events = log.events();
      if let Some(subject) = subject.as_deref() {
        events.retain(|event| event.subject.as_deref() == Some(subject));
      }
      let skip = events.len().saturating_sub(limit);
      let shown = &events[skip..];
      for event in shown {
        let detail = event.detail.as_deref().unwrap_or("");
        println!(
          "{:<19}  {:<20}  {:<7}  {:<16}  {:<32}  {:<12}  {:<8}  {:<16}  {}",
          format_timestamp(event.at),
          event.actor,
          event.outcome.label(),
          event.action.label(),
          event.entry.as_deref().unwrap_or("-"),
          event.source.as_deref().unwrap_or("-"),
          event.visibility.map_or("-", |band| band.as_str()),
          event.subject.as_deref().unwrap_or("-"),
          detail
        );
      }
      if shown.is_empty() {
        info!("no audit events");
      }
    }
  }
  Ok(())
}
