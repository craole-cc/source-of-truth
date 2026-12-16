use crate::__internal::prelude::*;
export_module!(connection::client);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Kind {
  OpenBot,
  Codex,
  Pi,
  Hermes,
  Copilot,
}

impl Kind {
  #[must_use]
  pub const fn id(self) -> &'static str {
    match self {
      Self::OpenBot => "openbot",
      Self::Codex => "codex",
      Self::Pi => "pi",
      Self::Hermes => "hermes",
      Self::Copilot => "copilot",
    }
  }

  #[must_use]
  pub fn from_id(value: &str) -> Option<Self> {
    match value {
      "openbot" => Some(Self::OpenBot),
      "codex" => Some(Self::Codex),
      "pi" => Some(Self::Pi),
      "hermes" => Some(Self::Hermes),
      "copilot" => Some(Self::Copilot),
      _ => None,
    }
  }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase {
  Ready,
  Installed,
  Conflict,
  Unavailable,
  InvalidConfig,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Status {
  pub client: Kind,
  pub phase: Phase,
  pub entry_name: Option<String>,
  /// Whether the controls may remove the matching user-level entry.
  pub removable: bool,
  /// Whether Home Manager owns the Hermes configuration file.
  pub managed: bool,
  pub detail: String,
  pub config_path: String,
}
