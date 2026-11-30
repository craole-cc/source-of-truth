pub mod app;
pub mod home;
pub mod notes;

#[sot_macros::prelude(exports(
  app as web_topcoat_shared,
  home as web_topcoat_home,
  notes as web_topcoat_notes,
))]
mod exports {
  pub use super::{
    app,
    home,
    notes,
  };
}

pub use {
  __internal::prelude as _prelude,
  exports::{
    __internal,
    prelude,
  },
};
