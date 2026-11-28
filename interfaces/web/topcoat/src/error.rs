use crate::prelude::*;

pub type Result<T> = StdResult<T, Error>;
pub type Report<T> = MietteResult<T>;

#[derive(Debug, ThisError, Diagnostic)]
pub enum Error {
  #[error("PORT must be a valid port number")]
  InvalidPort {
    #[source]
    source: ParseIntError,
  },
  #[error("Could not bind the web server to localhost:{port}")]
  Bind {
    port: u16,
    #[source]
    source: IOError,
  },
  #[error("The web server stopped unexpectedly")]
  Serve {
    #[source]
    source: IOError,
  },
}
