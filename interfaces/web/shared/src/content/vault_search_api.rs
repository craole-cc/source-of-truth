use std::{
  future::Future,
  pin::Pin,
};

pub type VaultFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum VaultPhase {
  SettingUp,
  Ready,
  Refreshing,
  Failed,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultStatus {
  pub phase: VaultPhase,
  /// Whether a previously prepared snapshot remains available.
  pub ready: bool,
  pub last_error: Option<String>,
  pub source_commit: Option<String>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct VaultSearchResult {
  pub title: String,
  pub path: String,
  pub snippet: String,
  pub score: Option<f64>,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultEntry {
  pub title: String,
  pub path: String,
  pub content: String,
}

/// Editable Markdown body with the frontmatter and visibility fields kept out of the editor.
#[derive(Clone, Debug, Eq, PartialEq)]
pub struct VaultDraft {
  pub title: String,
  pub path: String,
  pub body: String,
  /// Opaque content revision used to reject stale writes.
  pub revision: String,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub enum VaultSaveError {
  Conflict,
  Failure(String),
}

pub trait VaultSearch: Send + Sync {
  fn status(&self) -> VaultFuture<'_, VaultStatus>;
  fn search(&self, query: String, limit: usize) -> VaultFuture<'_, Result<Vec<VaultSearchResult>, String>>;
  fn read(&self, path: String) -> VaultFuture<'_, Result<VaultEntry, String>>;
  fn edit(&self, path: String) -> VaultFuture<'_, Result<VaultDraft, String>>;
  fn save(&self, path: String, revision: String, body: String) -> VaultFuture<'_, Result<VaultEntry, VaultSaveError>>;
  /// Schedule a refresh and return immediately. Repeated calls while work is
  /// underway are coalesced into the active refresh.
  fn refresh(&self) -> VaultFuture<'_, Result<(), String>>;
  /// Stable owner-only stdio launcher for an app-managed MCP connection.
  fn connection_command(&self) -> VaultFuture<'_, Option<String>> {
    Box::pin(async { None })
  }
  /// Explains why the app-managed MCP launcher is unavailable, if applicable.
  fn connection_error(&self) -> VaultFuture<'_, Option<String>> {
    Box::pin(async { None })
  }
  /// Verifies the current indexed search and read tools through the active mirror.
  fn verify_connection(&self) -> VaultFuture<'_, Result<String, String>> {
    Box::pin(async { Err("App-managed MCP connections are unavailable.".into()) })
  }
}
