/// Configuration errors and result types.
pub mod error {
  mod core;

  pub use self::core::{
    Error,
    Report,
    Result,
  };
}
