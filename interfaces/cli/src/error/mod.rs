//! Errors and result types for the command-line interface.

#[allow(unused_imports)]
mod core;
pub mod vault;

#[cfg(test)]
mod tests;

use crate::__internal::prelude::*;

export_module!(error);
