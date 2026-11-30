//! Procedural generation of module preludes.

pub mod collect;
pub mod definition;
pub mod expand;
pub mod options;

pub mod __internal {
  pub mod prelude {
    pub use {
      super::super::prelude::*,
      crate::__internal::prelude::*,
    };
  }
}

pub mod prelude {
  pub use super::{
    collect::{
      add_definition,
      check_alias_collisions,
      collect_definitions,
      explicit_definition,
    },
    definition::{
      AliasKind,
      Definition,
      Namespace,
      conditional_attributes,
      definition,
    },
    expand::expand_prelude,
    options::{
      ExportSpec,
      Options,
    },
  };
}
