#[sot_macros::prelude(prefix = "app")]
mod values {
  pub const TITLE: &str = "Source of Truth";

  pub const fn title() -> &'static str {
    TITLE
  }
}

#[test]
fn exposes_the_procedural_attribute() {
  assert_eq!(values::prelude::APP_TITLE, "Source of Truth");
  assert_eq!(values::prelude::app_title(), "Source of Truth");
}

mod content {
  #[sot_macros::prelude(prefix = "app")]
  pub mod app {
    pub const TITLE: &str = "Source of Truth";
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
  assert_eq!(content::app::TITLE, "Source of Truth");
  assert_eq!(content::app::__internal::prelude::TITLE, content::app::TITLE);
  assert_eq!(content::app::prelude::APP_TITLE, content::app::TITLE);
  assert_eq!(content::APP_TITLE, content::app::TITLE);
  assert_eq!(content::__internal::prelude::APP_TITLE, content::app::TITLE);
  assert_eq!(content::prelude::CONTENT_APP_TITLE, content::app::TITLE);
  assert_eq!(__internal::prelude::CONTENT_APP_TITLE, content::app::TITLE);
  assert_eq!(prelude::WEB_CONTENT_APP_TITLE, content::app::TITLE);
  assert_eq!(WEB_CONTENT_APP_TITLE, content::app::TITLE);
}
