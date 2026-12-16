#[macros::prelude(prefix = "app")]
mod values {
  pub const TITLE: &str = "Example Vault";

  pub const fn title() -> &'static str {
    TITLE
  }
}

#[test]
fn exposes_the_procedural_attribute() {
  assert_eq!(values::prelude::APP_TITLE, "Example Vault");
  assert_eq!(values::prelude::app_title(), "Example Vault");
}

mod content {
  #[macros::prelude(prefix = "app")]
  pub mod app {
    pub const TITLE: &str = "Example Vault";
  }

  pub mod __internal {
    pub mod prelude {
      pub use super::super::app::prelude::*;
    }
  }

  pub use __internal::prelude::*;

  pub mod prelude {
    pub use super::__internal::prelude::APP_TITLE as CONTENT_APP_TITLE;
  }
}

mod __internal {
  pub mod prelude {
    pub use super::super::content::prelude::*;
  }
}

mod prelude {
  pub use super::__internal::prelude::CONTENT_APP_TITLE as WEB_CONTENT_APP_TITLE;
}

pub use prelude::*;

#[test]
fn names_follow_the_module_hierarchy() {
  assert_eq!(content::app::TITLE, "Example Vault");
  assert_eq!(content::app::__internal::prelude::TITLE, content::app::TITLE);
  assert_eq!(content::app::prelude::APP_TITLE, content::app::TITLE);
  assert_eq!(content::APP_TITLE, content::app::TITLE);
  assert_eq!(content::__internal::prelude::APP_TITLE, content::app::TITLE);
  assert_eq!(content::prelude::CONTENT_APP_TITLE, content::app::TITLE);
  assert_eq!(__internal::prelude::CONTENT_APP_TITLE, content::app::TITLE);
  assert_eq!(prelude::WEB_CONTENT_APP_TITLE, content::app::TITLE);
  assert_eq!(WEB_CONTENT_APP_TITLE, content::app::TITLE);
}
