use crate::__internal::prelude::*;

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
      source: ConfigurationError,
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

pub(crate) use definitions::__internal;
pub use definitions::{
  Error,
  Report,
  Result,
};

impl From<ConfigurationError> for Error {
  fn from(source: ConfigurationError) -> Self {
    match source {
      ConfigurationError::InvalidServerPort(source) => Self::InvalidPort { source },
      source => Self::Configuration { source },
    }
  }
}
