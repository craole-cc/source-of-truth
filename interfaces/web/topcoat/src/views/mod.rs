pub mod app;
pub mod home;
pub mod notes;

pub mod _prelude {
  pub use super::{
    app,
    home,
    notes,
  };
}
pub mod prelude {
  pub use super::_prelude::{
    app as web_topcoat_shared,
    home as web_topcoat_home,
    notes as web_topcoat_notes,
  };
}
