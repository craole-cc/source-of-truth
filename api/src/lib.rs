//! Who may do it: visibility, principals, authorization, and the `Store`
//! contract shared by the engine, the web adapter, and the HTTP plane (§3).
//!
//! The crate has one job: every entry point calls [`authz::gate`] with a
//! [`principal::Principal`], and nothing else decides access. [`guarded::Guarded`]
//! decorates a [`store::Store`] so consumers never hold the raw store.

#[cfg(feature = "client")]
pub mod agents;
#[cfg(feature = "client")]
pub mod audit;
pub mod authz;
pub mod codes;
#[cfg(feature = "client")]
pub mod credentials;
pub mod entry;
pub mod error;
#[cfg(feature = "client")]
pub mod grants;
pub mod guarded;
#[cfg(feature = "http")]
pub mod http;
#[cfg(feature = "client")]
pub mod invites;
pub mod principal;
#[cfg(feature = "client")]
pub mod proposals;
#[cfg(feature = "client")]
pub mod sessions;
pub mod store;
#[cfg(feature = "client")]
pub mod tokens;
pub mod visibility;

/// Names used to implement the api crate.
pub mod __internal {
  /// Shared imports for implementation modules.
  pub mod prelude {
    pub use {
      crate::{
        codes::ErrorCode,
        error::Error as ApiError,
        visibility::Visibility,
      },
      std::result::Result as StdResult,
    };
  }
}

/// Public, context-qualified aliases for the api surface.
pub mod prelude {
  pub use crate::{
    codes::ErrorCode as ApiErrorCode,
    error::Error as ApiError,
  };
}

pub use {
  crate::__internal::prelude as _prelude,
  authz::{
    Action,
    gate,
    gate_visibility_change,
  },
  codes::ErrorCode,
  entry::{
    Draft,
    Entry,
    EntryId,
    Hit,
    Query,
    Revision,
  },
  error::{
    Error,
    Report,
    Result,
  },
  guarded::Guarded,
  prelude::*,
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
