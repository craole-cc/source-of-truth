//! Project defaults generated from workspace metadata.

include!(concat!(env!("OUT_DIR"), "/metadata.rs"));

/// Resolve the web server port from the environment or workspace defaults.
pub fn server_port() -> Result<u16, std::num::ParseIntError> {
  match std::env::var("SOT_SERVER_PORT").or_else(|_| std::env::var("PORT")) {
    Ok(value) => value.parse(),
    Err(_) => Ok(DEFAULT_SERVER_PORT),
  }
}
