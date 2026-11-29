//! Framework-independent web content and styling.

// TODO: We need to separate app layout/style from home
pub mod content;

pub mod _internal {
  pub mod prelude {
    pub use crate::{
      content::_internal::prelude::*,
      sot-macros::{
        define_modules,
        define_preludes,
      },
    };
  }
}

pub mod prelude {
  pub use crate::content::prelude::*;
}
