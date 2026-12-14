//! Errors and result types for the command-line interface.

mod core;
pub mod vault;

#[cfg(test)]
mod tests;

pub use self::core::{
  Error,
  Report,
  Result,
};
