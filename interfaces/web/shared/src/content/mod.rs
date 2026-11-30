include!("app.rs");
include!("home.rs");
include!("notes.rs");

pub mod __internal {
  pub mod prelude {
    pub use super::super::{
      app as app_content,
      home as home_content,
      notes as notes_content,
    };
  }
}

pub mod prelude {
  pub use super::__internal::prelude::{
    app_content as web_app_content,
    home_content as web_home_content,
    notes_content as web_notes_content,
  };
}
