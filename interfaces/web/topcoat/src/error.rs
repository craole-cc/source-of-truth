#[sot_macros::prelude(prefix = "web_topcoat")]
mod definitions {
  use crate::_prelude::*;

  pub type Result<T> = StdResult<T, Error>;
  pub type Report<T> = MietteResult<T>;

  #[derive(Debug, miette::Diagnostic, thiserror::Error)]
  pub enum Error {
    #[error("PORT must be a valid port number")]
    InvalidPort {
      #[source]
      source: ParseIntError,
    },
    #[error("Could not resolve the web server port")]
    Configuration {
      #[source]
      source: sot_configuration::Error,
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
}

pub use definitions::{
  __internal,
  __internal::prelude as _prelude,
  Error,
  Report,
  Result,
  prelude,
};

impl From<sot_configuration::Error> for Error {
  fn from(source: sot_configuration::Error) -> Self {
    match source {
      sot_configuration::Error::InvalidServerPort(source) => Self::InvalidPort { source },
      source => Self::Configuration { source },
    }
  }
}
