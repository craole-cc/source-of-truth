//! Project-aware rule selection and catalog capture.

use crate::__internal::prelude::*;

export_module!(rules);

pub(crate) mod fields;
mod files;
/// Rule selection operations and their caller-facing types.
pub mod select;

sot_macros::export_module!(manual => pub use self::{
  fields::Scope,
  select::{
    Context,
    MATCH_BUDGET,
    matches_scope,
    run,
  },
};);
