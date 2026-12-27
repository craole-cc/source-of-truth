//! Stable API error shape (§3.4): miette stays for CLI rendering, this
//! shape for JSON. The HTTP layer renders `{ "error": { code, message } }`
//! from [`Error`].

mod core;

pub use self::core::{
  Error,
  Report,
  Result,
};
