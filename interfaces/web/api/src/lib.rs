pub mod connection;
pub mod error;
pub mod search;
pub mod setup;

macros::export_tree! {
  root = "src/lib.rs",
  prefix = "web-api",
  merge = true,
  overrides {
      search(prefix = ""),
      error(prefix = "", internal_prefix = "") {
        core(prefix = "", internal_prefix = ""),
      },
      connection(prefix = ""),
      // setup(prefix = "setup"),
  }
}

pub mod __internal {
  pub mod prelude {
    pub(crate) use macros::export_module;
    export_module!(crate, internal);
    pub use {
      miette::{
        Diagnostic,
        Result as MietteResult,
      },
      std::{
        future::Future as StdFuture,
        path::PathBuf,
        pin::Pin,
        result::Result as StdResult,
      },
    };
  }
}

pub mod prelude {
  crate::__internal::prelude::export_module!(crate, public);
}

pub use {
  crate::__internal::prelude as _prelude,
  configuration::content::web as content,
};
