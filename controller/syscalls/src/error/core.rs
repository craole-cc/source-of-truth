use crate::__internal::prelude::*;

/// Failure of a syscall shim: the OS error reported by the kernel.
pub type Error = io::Error;

/// Result of a syscall shim operation.
pub type Result<T> = std::result::Result<T, Error>;

/// Report returned by a syscall shim operation.
pub type Report<T> = std::result::Result<T, Error>;
