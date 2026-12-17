//! The `Store` contract (§3.1, §3.3): dyn-safe, principal-first, with
//! the `VaultFuture` alias moved here from web-shared (§3.2).
//!
//! The engine implements [`Store`] ungated; [`crate::Guarded`] is the
//! decorator web and CLI hold.

use {
  crate::{
    entry::{
      Draft,
      Entry,
      EntryId,
      Hit,
      Query,
      Revision,
    },
    error::ApiError,
    principal::Principal,
    visibility::Visibility,
  },
  serde::{
    Deserialize,
    Serialize,
  },
  std::{
    future::Future,
    pin::Pin,
  },
};

/// Boxed sendable future used across the store boundary (§3.2).
pub type VaultFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// Index phase reported by [`Store::status`].
#[derive(Clone, Copy, Debug, Eq, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Phase {
  /// No vault configured or first setup running.
  SettingUp,
  /// Index current.
  Ready,
  /// A refresh is underway.
  Refreshing,
  /// The last refresh failed.
  Failed,
}

/// Index health plus source commit (§3.4 `GET /status`).
#[derive(Clone, Debug, Eq, PartialEq, Deserialize, Serialize)]
pub struct Status {
  /// Index phase.
  pub phase: Phase,
  /// Whether a previously prepared snapshot remains available.
  pub ready: bool,
  /// Detail of the last failure.
  pub last_error: Option<String>,
  /// Source commit the index was built from.
  pub source_commit: Option<String>,
}

/// The store every consumer goes through (§3.1). Implementations are
/// ungated; authorization happens in [`crate::Guarded`].
pub trait Store: Send + Sync {
  /// Full-text search; results arrive pre-authorization and are
  /// post-filtered by the guard (§3.3).
  fn search(&self, principal: &Principal, query: Query) -> VaultFuture<'_, Result<Vec<Hit>, ApiError>>;

  /// Loads one entry. Existence is decided by the store; visibility is
  /// gated by the guard.
  fn read(&self, principal: &Principal, id: EntryId) -> VaultFuture<'_, Result<Entry, ApiError>>;

  /// Creates or updates an entry; revision conflicts → 409 (§3.4).
  fn save(&self, principal: &Principal, draft: Draft) -> VaultFuture<'_, Result<Entry, ApiError>>;

  /// Promotes or demotes visibility (§3.4 `PATCH`); write on both
  /// sides is the guard's job.
  fn set_visibility(
    &self,
    principal: &Principal,
    id: EntryId,
    to: Visibility,
    revision: Revision,
  ) -> VaultFuture<'_, Result<Entry, ApiError>>;

  /// Removes the entry; git history is the undo (§3.7).
  fn delete(&self, principal: &Principal, id: EntryId) -> VaultFuture<'_, Result<(), ApiError>>;

  /// Index phase and source commit; any principal (§3.4).
  fn status(&self) -> VaultFuture<'_, Status>;

  /// Schedules an index refresh; admin only (§3.4).
  fn refresh(&self, principal: &Principal) -> VaultFuture<'_, Result<(), ApiError>>;
}
