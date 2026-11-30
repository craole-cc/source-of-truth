//> Imports
use crate::_prelude::*;

//> Exports
pub mod _prelude {
  pub use super::{
    Error,
    Report,
    Result,
  };
}
pub mod prelude {
  pub use super::_prelude::{
    Error as WebTopcoatError,
    Report as WebTopcoatReport,
    Result as WebTopcoatResult,
  };
}

//> Core
pub type Result<T> = StdResult<T, Error>;
pub type Report<T> = MietteResult<T>;

#[derive(Debug, ThisError, Diagnostic)]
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
