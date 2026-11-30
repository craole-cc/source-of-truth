pub mod module_definition;
mod terminal_output;
pub use sot_macros_proc::{
  export_tree,
  exports,
  prelude,
};

pub mod __internal {
  pub mod prelude {
    pub use {
      crate::terminal_output::ensure_subscriber,
      paste,
      tracing,
    };
  }
}

pub mod prelude {
  pub use crate::{
    debug,
    error,
    info,
    trace,
    warn,
  };
}
