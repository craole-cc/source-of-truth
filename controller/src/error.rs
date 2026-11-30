#[sot_macros::prelude(prefix = "controller_error")]
pub mod definitions {
  use crate::__internal::prelude::*;

  pub type Result<T> = StdResult<T, Error>;

  #[derive(Debug, miette::Diagnostic, thiserror::Error)]
  pub enum Error {
    #[error("controller operation failed")]
    Operation {
      #[source]
      source: Box<dyn miette::Diagnostic + Send + Sync>,
    },
    #[error("could not signal process {pid}")]
    RunSignal {
      pid: u32,
      #[source]
      source: IOError,
    },
    #[error("failed to stop process {pid}")]
    SignalFailed { pid: u32 },
  }

  impl From<miette::Report> for Error {
    fn from(source: miette::Report) -> Self {
      Self::Operation { source: source.into() }
    }
  }
}

pub use definitions::{
  Error,
  Result,
  prelude,
};
