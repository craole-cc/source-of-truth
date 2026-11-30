//! Framework-independent web content and styling.

// TODO: We need to separate app layout/style from home
pub mod content;

pub mod __internal {
  pub mod prelude {
    pub use {
      crate::content::__internal::prelude::*,
      sot_macros::{
        define_modules,
        define_preludes,
      },
    };
  }
}

pub mod prelude {
  pub use crate::content::prelude::*;
}

#[cfg(test)]
mod tests {
  use crate::prelude::*;
  #[test]
  fn names_resolve() {
    assert_eq!(web_app_content::prelude::APP_TITLE, "Source of Truth");
    assert_eq!(web_home_content::prelude::HOME_TITLE, "Source of Truth");
    assert_eq!(web_home_content::prelude::HOME_PRINCIPLES.len(), 3);
    assert_eq!(web_notes_content::prelude::NOTES_ROUTE, "/notes");
    assert_eq!(web_notes_content::prelude::NOTES_TITLE, "Public Notes");
    assert_ne!(web_app_content::prelude::APP_STYLESHEET, "");
  }
}
