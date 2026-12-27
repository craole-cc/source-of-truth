mod terminal_output;
pub use macros_proc::{
  export_tree,
  prelude,
};

mod export_definition;

/// Errors of the macros crate.
pub mod error;

pub mod __internal {
  pub mod prelude {
    pub use {
      crate::terminal_output::ensure_subscriber,
      tracing,
    };
  }
}

pub mod prelude {
  pub use crate::{
    debug,
    error_log,
    export_module,
    export_tree,
    info,
    trace,
    warn,
  };
}

#[allow(unused_imports)]
pub use prelude::*;
