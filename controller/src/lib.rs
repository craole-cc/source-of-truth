//! Owns the Source of Truth application and `NoteDiscovery` process lifecycle.

sot_macros::export_tree! {
  root = "src/lib.rs",
  prefix = "controller",
  merge = true,
  module_aliases = true,
  modules { app }
}

pub mod app;
pub mod error;
mod notes;
mod paths;
mod proc;
mod registry;
mod supervisor;

pub mod __internal {
  pub mod prelude {
    pub(crate) use sot_macros::export_module;
    export_module!(crate, internal);
    pub(crate) use std::{
      io::Error as IOError,
      result::Result as StdResult,
    };
  }
}

pub use __internal::prelude as _prelude;

pub mod prelude {
  use crate::__internal::prelude::export_module;
  export_module!(crate, public);
  pub use crate::{
    app::{
      is_running,
      restart,
      run,
      stop,
    },
    error::{
      Error,
      Result,
      prelude::{
        ControllerErrorError,
        ControllerErrorResult,
      },
    },
  };
}

pub use prelude::*;
