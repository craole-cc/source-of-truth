use crate::__internal::prelude::*;
export_module!(api::connect);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConnectClient {
  OpenBot,
  Codex,
  Pi,
  Hermes,
  Copilot,
}

impl ConnectClient {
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
pub enum ConnectClientPhase {
  Ready,
  Installed,
  Conflict,
  Unavailable,
  InvalidConfig,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct ConnectClientStatus {
  pub client: ConnectClient,
  pub phase: ConnectClientPhase,
  pub entry_name: Option<String>,
  /// Whether the controls may remove the matching user-level entry.
  pub removable: bool,
  /// Whether Home Manager owns the Hermes configuration file.
  pub managed: bool,
  pub detail: String,
  pub config_path: String,
}

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum LocalServicePhase {
  Unsupported,
  Disabled,
  Enabled,
  Active,
  Failed,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct LocalServiceStatus {
  pub phase: LocalServicePhase,
  pub enabled: bool,
  pub active: bool,
  pub detail: String,
}
