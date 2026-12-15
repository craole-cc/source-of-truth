//! Skill, memory, and unscoped metadata selection.

use crate::{
  __internal::prelude::*,
  error,
};

export_module!(skills);

mod common;
mod fields;
mod record;
/// Skill selection operations and their caller-facing types.
pub mod select;

sot_macros::export_module!(manual => pub use self::select::{
  catalog_bytes,
  select_skills,
};);
