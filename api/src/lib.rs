//! Who may do it: visibility, principals, authorization, and the `Store`
//! contract shared by the engine, the web adapter, and the HTTP plane (§3).
//!
//! The crate has one job: every entry point calls [`authz::gate`] with a
//! [`principal::Principal`], and nothing else decides access. [`guarded::Guarded`]
//! decorates a [`store::Store`] so consumers never hold the raw store.

pub mod authz;
pub mod entry;
pub mod error;
pub mod guarded;
#[cfg(feature = "http")]
pub mod http;
pub mod principal;
pub mod store;
#[cfg(feature = "client")]
pub mod tokens;
pub mod visibility;

pub use {
  authz::{
    Action,
    gate,
    gate_visibility_change,
  },
  entry::{
    Draft,
    Entry,
    EntryId,
    Hit,
    Query,
    Revision,
  },
  error::{
    ApiError,
    ErrorCode,
  },
  guarded::Guarded,
  principal::{
    Actor,
    Principal,
    Role,
    Scopes,
  },
  store::{
    Phase,
    Status,
    Store,
    VaultFuture,
  },
  visibility::{
    UnknownVisibility,
    Visibility,
  },
};
