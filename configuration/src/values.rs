use crate::__internal::prelude::*;

/// Read a brand-prefixed application environment variable (`{ENV_PREFIX}_{key}`).
///
/// The only sanctioned way for other crates to read application-scoped
/// environment variables (R2): callers never spell the prefix themselves.
///
/// # Errors
/// Returns [`std::env::VarError`] when the variable is absent or not unicode.
pub fn env(key: &str) -> std::result::Result<String, std::env::VarError> {
  std::env::var(format!("{ENV_PREFIX}_{key}"))
}

/// [`env`] as an [`std::ffi::OsString`]; `None` when absent.
#[must_use]
pub fn env_os(key: &str) -> Option<std::ffi::OsString> {
  std::env::var_os(format!("{ENV_PREFIX}_{key}"))
}

/// The fully prefixed name of an application environment variable — for
/// setters (subprocess `.env`, test fixtures) that must spell the real name.
#[must_use]
pub fn env_key(key: &str) -> String {
  format!("{ENV_PREFIX}_{key}")
}

/// Read a third-party contract variable by literal name (HOST, PATH, PRJ_*…).
///
/// Keeps the inventory of every environment variable the system reads inside
/// this crate, without applying the brand prefix to foreign contracts.
///
/// # Errors
/// Returns [`std::env::VarError`] when the variable is absent or not unicode.
pub fn external(key: &str) -> std::result::Result<String, std::env::VarError> {
  std::env::var(key)
}

/// [`external`] as an [`std::ffi::OsString`]; `None` when absent.
#[must_use]
pub fn external_os(key: &str) -> Option<std::ffi::OsString> {
  std::env::var_os(key)
}
