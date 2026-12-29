#[allow(unused_imports)]
use crate::__internal::prelude::*;

/// Failures in the macros crate. The crate defines no fallible runtime
/// operations, so the error type is uninhabited.
#[allow(clippy::empty_enums)]
#[derive(Debug)]
pub enum Error {}

/// Result of a macros operation.
pub type Result<T> = std::result::Result<T, Error>;

/// Report returned by a macros operation.
pub type Report<T> = std::result::Result<T, Error>;
