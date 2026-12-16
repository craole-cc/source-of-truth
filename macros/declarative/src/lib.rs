mod terminal_output;
pub use macros_proc::{
  export_tree,
  prelude,
};

/// Install the exports declared by `export_tree!` for the current crate.
#[macro_export]
#[allow(clippy::crate_in_macro_def)] // The generated macro belongs to the calling crate.
macro_rules! export_module {
  ($($tokens:tt)*) => {
    crate::__export_module! { $($tokens)* }
  };
}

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
    error,
    export_module,
    export_tree,
    info,
    trace,
    warn,
  };
}
