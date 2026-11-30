use sot_macros_proc::prelude;

#[prelude(
  prefix = "app",
  suffix = "content",
  exports(
    Generated as ExplicitGenerated,
    #[cfg(any())] GeneratedWhenDisabled as DisabledGenerated,
  ),
)]
mod values {
  use std::string::String;

  pub const TITLE: &str = "Source of Truth";

  #[derive(Debug, Clone)]
  pub struct Example {
    pub name: String,
  }

  #[cfg_attr(all(), derive(Clone))]
  pub struct ConditionalDerive;

  #[derive(Debug, Clone, Copy, PartialEq, Eq)]
  pub enum State {
    Ready,
    Done,
  }

  pub type Alias = Example;

  pub const fn example() -> &'static str {
    let _ = private_helper();
    TITLE
  }

  pub fn make_name(value: &str) -> String {
    value.to_owned()
  }

  const PRIVATE_VALUE: bool = true;

  const fn private_helper() -> bool {
    PRIVATE_VALUE
  }

  #[cfg_attr(not(any()), cfg(any()))]
  pub const OMITTED: bool = true;

  macro_rules! make_item {
    () => {
      pub struct Generated;
    };
  }

  make_item!();

  #[allow(clippy::needless_bool)]
  pub const fn lint_fixture(value: bool) -> bool {
    if value { true } else { false }
  }
}

#[prelude(suffix = "kind")]
mod suffixed {
  pub const NAME: &str = "kind";
  pub struct Thing;
  pub const fn go() {}
}

#[prelude]
mod plain {
  pub type Number = u32;
}

#[prelude(prefix = "app")]
mod prefixed {
  pub const fn example() -> u8 {
    7
  }
}

mod import_source {
  pub struct Imported;
  pub struct Globbed;
}

#[prelude(exports(Imported as VisibleImported, Globbed as VisibleGlobbed))]
mod imported {
  pub use crate::import_source::*;
}

#[prelude]
mod raw_keyword {
  pub const fn r#type() {}
}

#[test]
fn aliases_cover_item_kinds_and_affixes() {
  use values::prelude::*;

  assert_eq!(APP_TITLE_CONTENT, "Source of Truth");
  assert_eq!(app_example_content(), "Source of Truth");
  assert_eq!(app_make_name_content("name"), "name");
  let example = AppExampleContent {
    name: String::from("visible"),
  };
  let _: AppConditionalDeriveContent = AppConditionalDeriveContent;
  assert_eq!(example.name, "visible");
  let _: AppAliasContent = example;
  assert!(matches!(AppStateContent::Ready, AppStateContent::Ready));
  assert!(matches!(AppStateContent::Done, AppStateContent::Done));
  let _: ExplicitGenerated;
  assert_eq!(values::TITLE, "Source of Truth");
  assert_eq!(values::__internal::prelude::TITLE, "Source of Truth");
  assert!(!values::lint_fixture(false));
}

#[test]
fn suffix_and_unaffixed_exports_are_available() {
  assert_eq!(suffixed::prelude::NAME_KIND, "kind");
  let _: suffixed::prelude::ThingKind = suffixed::Thing;
  suffixed::prelude::go_kind();
  let _: plain::prelude::Number = 7;
  assert_eq!(prefixed::prelude::app_example(), 7);
  raw_keyword::prelude::r#type();
  let _: imported::__internal::prelude::Imported = import_source::Imported;
  let _: imported::__internal::prelude::VisibleImported = import_source::Imported;
  let _: imported::prelude::VisibleImported = import_source::Imported;
  let _: imported::prelude::VisibleGlobbed = import_source::Globbed;
}
