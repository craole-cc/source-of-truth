use crate::__internal::prelude::export_tree;

export_tree! {
  root = "tests/native_hierarchy/main.rs",
  prefix = "web",
  overrides { content { app(suffix = "copy"), vault(prefix = "cli_vault", internal_prefix = "vault") } }
}

pub mod content;

pub mod __internal {
  pub mod prelude {
    pub(crate) use sot_macros::prelude::{
      export_module,
      export_tree,
    };
    pub use std::string::String as SharedString;
    export_module!(crate, internal);
  }
}

#[test]
fn native_module_hierarchy() {
  assert_eq!(content::app::TITLE, "Source of Truth");
  assert_eq!(WEB_CONTENT_LABEL, "parent");
  assert_eq!(WEB_CONTENT_APP_TEST_ONLY_COPY, "enabled");
  #[cfg(target_os = "linux")]
  assert_eq!(WEB_CONTENT_APP_LINUX_ONLY_COPY, "linux");
  #[cfg(target_os = "windows")]
  assert_eq!(WEB_CONTENT_APP_WINDOWS_ONLY_COPY, "windows");
  assert_eq!(content::app::__internal::prelude::TITLE, content::app::TITLE);
  assert_eq!(content::app::prelude::APP_TITLE_COPY, content::app::TITLE);
  assert_eq!(content::__internal::prelude::APP_TITLE_COPY, content::app::TITLE);
  assert_eq!(content::APP_TITLE_COPY, content::app::TITLE);
  assert_eq!(content::prelude::CONTENT_APP_TITLE_COPY, content::app::TITLE);
  assert_eq!(__internal::prelude::CONTENT_APP_TITLE_COPY, content::app::TITLE);
  assert_eq!(CONTENT_APP_TITLE_COPY, content::app::TITLE);
  assert_eq!(prelude::WEB_CONTENT_APP_TITLE_COPY, content::app::TITLE);
  assert_eq!(WEB_CONTENT_APP_TITLE_COPY, content::app::TITLE);
  assert_eq!(WEB_CONTENT_APP_FROM_FILE_COPY, "native asset\n");
  assert_eq!(web_content_app_title_copy(), "Source of Truth");
}

#[test]
fn independent_internal_and_public_aliases_keep_the_same_type() {
  let _: Option<content::vault::__internal::prelude::VaultError> = None::<content::vault::Error>;
  let _: Option<content::vault::prelude::CliVaultError> = None::<content::vault::Error>;
  let _: Option<content::__internal::prelude::VaultError> = None::<content::vault::Error>;
  let _: Option<content::VaultError> = None::<content::vault::Error>;
  let _: Option<content::prelude::ContentCliVaultError> = None::<content::vault::Error>;
  let _: Option<prelude::WebContentCliVaultError> = None::<content::vault::Error>;
  let _: Option<WebContentCliVaultError> = None::<content::vault::Error>;
  assert!(std::hint::black_box(content::vault::__internal::prelude::VAULT_ENABLED));
  assert!(std::hint::black_box(content::vault::prelude::CLI_VAULT_ENABLED));
  assert!(std::hint::black_box(content::VAULT_ENABLED));
  assert!(std::hint::black_box(WEB_CONTENT_CLI_VAULT_ENABLED));
}
