#[allow(unused_imports)]
use crate::__internal::prelude::*;

/// Install the exports declared by `export_tree!` for the current crate.
#[macro_export]
#[allow(clippy::crate_in_macro_def)] // The generated macro belongs to the calling crate.
macro_rules! export_module {
  ($($tokens:tt)*) => {
    crate::__export_module! { $($tokens)* }
  };
}
