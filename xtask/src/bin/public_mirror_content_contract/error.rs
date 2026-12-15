//! Contract error types.

#[path = "error/core.rs"]
mod core;

pub use self::core::{
  Error,
  Report,
  Result,
};
