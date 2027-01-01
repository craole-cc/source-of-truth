//! Audit trail of who read/wrote what (§6 Phase 2).
//!
//! Every authenticated entry operation through `Guarded` appends
//! one JSON line to `audit.jsonl` beside the config file: who
//! (actor + invite subject), what (action, entry, visibility), and
//! whether the gate allowed it. Anonymous operations are never
//! recorded — they have no identity to audit — and a failed append
//! never fails the operation itself.

#[allow(unused_imports)]
use crate::__internal::prelude::*;
#[cfg(unix)]
use std::os::unix::fs::OpenOptionsExt;
use {
  crate::{
    principal::{
      Actor,
      Principal,
    },
    tokens::now_unix,
    visibility::Visibility,
  },
  serde::{
    Deserialize,
    Serialize,
  },
  std::path::PathBuf,
};

/// Entry operations the trail distinguishes.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub enum AuditAction {
  /// A search (detail carries the query text).
  Search,
  /// An entry read.
  Read,
  /// An entry save (create or update).
  Save,
  /// An entry delete.
  Delete,
  /// A visibility change (detail carries `from->to`).
  SetVisibility,
}

impl AuditAction {
  /// The CLI display label of this action.
  #[must_use]
  pub const fn label(self) -> &'static str {
    match self {
      Self::Search => "search",
      Self::Read => "read",
      Self::Save => "save",
      Self::Delete => "delete",
      Self::SetVisibility => "set-visibility",
    }
  }
}

/// Whether the gate allowed the operation.
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum AuditOutcome {
  /// The operation proceeded.
  Allowed,
  /// The gate denied it (403/404 as §3.3 decides).
  Denied,
}

impl AuditOutcome {
  /// The CLI display label of this outcome.
  #[must_use]
  pub const fn label(self) -> &'static str {
    match self {
      Self::Allowed => "allowed",
      Self::Denied => "denied",
    }
  }
}

/// One line of the trail.
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct AuditEvent {
  /// Unix seconds of the operation.
  pub at: u64,
  /// Who acted: `owner`, `session:<id>`, or `token:<id>`.
  pub actor: String,
  /// Invite subject (§6 grants) the principal acted under, if any.
  pub subject: Option<String>,
  /// What kind of operation it was.
  pub action: AuditAction,
  /// Entry id acted on; absent for searches.
  pub entry: Option<String>,
  /// Vault source acted in (§6 D3); absent for the canonical vault
  /// and for searches without a source filter. Defaulted so trails
  /// written before sources existed still parse.
  #[serde(default)]
  pub source: Option<String>,
  /// Entry visibility at decision time; absent for searches.
  pub visibility: Option<Visibility>,
  /// Whether the gate allowed the operation.
  pub outcome: AuditOutcome,
  /// Search query text, or a visibility transition (`from->to`).
  pub detail: Option<String>,
}

impl AuditEvent {
  /// Builds the event for one gated operation by `principal`.
  #[must_use]
  pub fn for_principal(
    principal: &Principal,
    action: AuditAction,
    entry: Option<String>,
    source: Option<String>,
    visibility: Option<Visibility>,
    outcome: AuditOutcome,
    detail: Option<String>,
  ) -> Self {
    Self {
      at: now_unix(),
      actor: actor_label(&principal.actor),
      subject: principal.invite_subject().map(ToOwned::to_owned),
      action,
      entry,
      source,
      visibility,
      outcome,
      detail,
    }
  }
}

fn actor_label(actor: &Actor) -> String {
  match actor {
    Actor::Anonymous => "anonymous".to_owned(),
    Actor::Session(id) => format!("session:{id}"),
    Actor::Token(id) => format!("token:{id}"),
    Actor::Owner => "owner".to_owned(),
  }
}

/// The append-only audit log: one JSON event per line.
///
/// Appends are best-effort by contract of the caller (`Guarded`
/// ignores errors): a full disk must not lock the owner out of
/// their vault, at the price of a possible gap in the trail.
#[derive(Clone, Debug)]
pub struct AuditLog {
  path: PathBuf,
}

impl AuditLog {
  /// Opens the log at `path`, creating it (and parent directories)
  /// on first append.
  #[must_use]
  pub const fn at(path: PathBuf) -> Self {
    Self { path }
  }

  /// Appends one event as a single JSON line.
  ///
  /// # Errors
  ///
  /// Returns an error when the log's parent directory cannot be
  /// created or the line cannot be written.
  pub fn record(&self, event: &AuditEvent) -> std::io::Result<()> {
    use std::io::Write;
    if let Some(parent) = self.path.parent()
      && !parent.as_os_str().is_empty()
    {
      std::fs::create_dir_all(parent)?;
    }
    let mut options = std::fs::OpenOptions::new();
    options.append(true).create(true);
    #[cfg(unix)]
    options.mode(0o600);
    let mut line = serde_json::to_string(event).map_err(std::io::Error::other)?;
    line.push('\n');
    options.open(&self.path)?.write_all(line.as_bytes())
  }

  /// Reads every parseable event, oldest first. A missing or
  /// unreadable log reads as empty, and a torn final line (a crash
  /// mid-append) is skipped rather than failing the whole trail.
  #[must_use]
  pub fn events(&self) -> Vec<AuditEvent> {
    let Ok(text) = std::fs::read_to_string(&self.path) else {
      return Vec::new();
    };
    text
      .lines()
      .filter_map(|line| serde_json::from_str(line).ok())
      .collect()
  }
}

#[cfg(test)]
mod tests {
  use {
    super::*,
    crate::principal::Role,
  };

  fn log(tag: &str) -> AuditLog {
    let directory = std::env::temp_dir().join(format!("sot-audit-{}-{tag}", std::process::id()));
    let _ = std::fs::remove_dir_all(&directory);
    AuditLog::at(directory.join("nested").join("audit.jsonl"))
  }

  fn sample() -> AuditEvent {
    AuditEvent::for_principal(
      &Principal::session_for_invite("s1", "invite-9", Role::Viewer),
      AuditAction::Read,
      Some("private/plan.md".to_owned()),
      Some("archive".to_owned()),
      Some(Visibility::Private),
      AuditOutcome::Denied,
      None,
    )
  }

  #[test]
  fn events_round_trip_with_actor_and_subject_labels() {
    let log = log("roundtrip");
    assert!(log.events().is_empty(), "missing log reads as empty");
    let event = sample();
    log.record(&event).expect("record");
    log
      .record(&AuditEvent::for_principal(
        &Principal::owner(),
        AuditAction::SetVisibility,
        Some("a.md".to_owned()),
        None,
        Some(Visibility::Private),
        AuditOutcome::Allowed,
        Some("private->internal".to_owned()),
      ))
      .expect("record");
    let events = log.events();
    assert_eq!(events.len(), 2);
    assert_eq!(events[0], event);
    assert_eq!(events[0].actor, "session:s1");
    assert_eq!(events[0].source.as_deref(), Some("archive"));
    assert_eq!(events[0].subject.as_deref(), Some("invite-9"));
    assert_eq!(events[1].actor, "owner");
    assert_eq!(events[1].subject, None);
    assert_eq!(events[1].detail.as_deref(), Some("private->internal"));
    assert!(events[0].at > 0);
  }

  #[test]
  fn pre_source_lines_still_parse_with_no_source() {
    let log = log("legacy");
    std::fs::create_dir_all(log.path.parent().expect("parent")).expect("mkdir");
    std::fs::write(
      &log.path,
      "{\"at\":1,\"actor\":\"owner\",\"subject\":null,\"action\":\"read\",\"entry\":\"a.md\",\"visibility\":\"private\",\"outcome\":\"allowed\",\"detail\":null}\n",
    )
    .expect("write legacy line");
    let events = log.events();
    assert_eq!(events.len(), 1);
    assert_eq!(events[0].source, None);
    assert_eq!(events[0].entry.as_deref(), Some("a.md"));
  }

  #[test]
  fn torn_lines_are_skipped_not_fatal() {
    let log = log("torn");
    log.record(&sample()).expect("record");
    let mut handle = std::fs::OpenOptions::new().append(true).open(&log.path).expect("open");
    std::io::Write::write_all(&mut handle, b"{\"at\":1,\"actor\":\"sess").expect("torn append");
    assert_eq!(log.events().len(), 1);
  }

  #[test]
  fn appends_create_parents_and_stay_private() {
    let log = log("atomic");
    log.record(&sample()).expect("record");
    #[cfg(unix)]
    {
      use std::os::unix::fs::PermissionsExt;
      let mode = std::fs::metadata(&log.path).expect("metadata").permissions().mode();
      assert_eq!(mode & 0o777, 0o600, "audit file mode {mode:o}");
    }
  }
}
