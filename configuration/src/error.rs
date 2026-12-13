/// Configuration errors and result types.
pub mod error {
  mod core;

  pub use self::core::{
    Error,
    Report,
    Result,
  };

  /// Internal aliases used by configuration modules.
  pub mod __internal {
    /// Error types shared within the crate.
    pub mod prelude {
      pub use super::super::{
        Error,
        Report,
        Result,
      };
    }
  }

  /// Contextual error aliases for consumers.
  pub mod prelude {
    pub use super::{
      Error as ErrorError,
      Report as ErrorReport,
      Result as ErrorResult,
    };
  }
}
