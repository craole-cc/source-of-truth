//! Generate exports through an inline module hierarchy.

mod expand;
mod source;

pub(crate) use expand::expand;
