use miette::Diagnostic;
use thiserror::Error;

pub(crate) type Result<T> = std::result::Result<T, Error>;

#[derive(Debug, Error, Diagnostic)]
pub(crate) enum Error {
  #[error("PORT must be valid Unicode")]
  InvalidPortEncoding {
    #[source]
    source: std::env::VarError,
  },
  #[error("PORT must be a valid port number")]
  InvalidPort {
    #[source]
    source: std::num::ParseIntError,
  },
  #[error("Could not bind the web server to localhost:{port}")]
  Bind {
    port: u16,
    #[source]
    source: std::io::Error,
  },
  #[error("The web server stopped unexpectedly")]
  Serve {
    #[source]
    source: std::io::Error,
  },
}
