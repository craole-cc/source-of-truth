use crate::__internal::prelude::export_tree;

export_tree! {
  root = "src/lib.rs",
  prefix = "web",
  overrides { content { app(suffix = "copy") } }
}

pub mod content;

pub mod __internal {
  pub mod prelude {
    pub(crate) use sot_macros::prelude::{
      export_module,
      export_tree,
    };
    pub use std::string::String as SharedString;
    export_module!(crate, internal);
  }
}
