pub mod search;
pub mod setup;
pub mod connect;
pub mod error;

macros::export_tree! {
  root = "src/lib.rs",
  prefix = "api",
  merge = true,
  overrides {
      connect(prefix = ""),
      search(prefix = ""),
      // setup(prefix = "setup"),
  }
}


pub mod __internal {
  pub mod prelude {
    pub(crate) use macros::export_module;
    export_module!(crate, internal);
    pub use {
      crate::error::{
        Error,
        Report,
        Result,
      },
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
  pub use {
    crate::error::{
      Error as WebSharedError,
      Report as WebSharedReport,
      Result as WebSharedResult,
    },
    configuration::content::web::{
      app as web_app_content,
      home as web_home_content,
      notes as web_notes_content,
      search as web_search_content,
      theme as web_theme_content,
    },
  };
}

pub use {
  crate::__internal::prelude as _prelude,
  error::{
    Error,
    Report,
    Result,
  },
  prelude::*,
};
