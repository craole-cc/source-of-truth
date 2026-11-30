sot_macros::export_tree! {
  root = "src",
  prefix = "web",
  modules { content { app(suffix = "copy") } }
}

pub mod content;

pub mod __internal {
  pub mod prelude {
    pub use std::string::String as SharedString;
    __sot_install!(crate_internal);
  }
}
