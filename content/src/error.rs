//! Crate-wide error type: each submodule keeps its own typed failures, and
//! [`Error`] groups them for callers that need one handle.

mod core;

pub use self::core::{
  Error,
  Report,
  Result,
};
