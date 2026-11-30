#[sot_macros::prelude(prefix = "error")]
pub mod error {
  use crate::__internal::prelude::*;

  /// Result of a controller operation.
  pub type Result<T> = StdResult<T, Error>;

  /// Errors returned while controlling a process.
  #[derive(Debug, miette::Diagnostic, thiserror::Error)]
  pub enum Error {
    /// The signal command could not be started.
    #[error("could not signal process {pid}")]
    RunSignal {
      pid: u32,
      #[source]
      source: IOError,
    },
    /// The signal command failed while the process was still running.
    #[error("failed to stop process {pid}")]
    SignalFailed { pid: u32 },
  }
}
