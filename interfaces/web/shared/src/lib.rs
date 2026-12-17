//! Framework-independent web content and styling.

// TODO: We need to separate app layout/style from home
pub mod content;
pub mod error;

pub mod __internal {
  pub mod prelude {
    pub use {
      crate::{
        content::__internal::prelude::*,
        error::{
          Error,
          Report,
          Result,
        },
      },
      miette::{
        Diagnostic,
        Result as MietteResult,
      },
      std::{
        future::Future,
        path::PathBuf,
        pin::Pin,
        result::Result as StdResult,
      },
    };
  }
}

pub mod prelude {
  pub use crate::{
    content::prelude::*,
    error::{
      Error as WebSharedError,
      Report as WebSharedReport,
      Result as WebSharedResult,
    },
  };
}

pub use {
  crate::__internal::prelude as _prelude,
  error::{
    Error,
    Report,
    Result,
  },
  prelude::*,
};

#[cfg(test)]
mod tests {
  use crate::prelude::*;
  #[test]
  fn names_resolve() {
    assert_eq!(web_app_content::prelude::APP_TITLE, configuration::APP_NAME);
    assert_eq!(crate::content::app::TITLE, configuration::APP_NAME);
    assert_eq!(crate::content::app::__internal::prelude::TITLE, configuration::APP_NAME);
    assert_eq!(web_home_content::prelude::HOME_TITLE, configuration::APP_NAME);
    assert_eq!(web_home_content::prelude::HOME_HOME_LEDGER_ROWS.len(), 9);
    assert_eq!(web_home_content::prelude::HOME_HOME_ROUTE_STATIONS.len(), 5);
    assert_eq!(web_notes_content::prelude::NOTES_ROUTE, "/notes");
    assert_eq!(web_notes_content::prelude::NOTES_TITLE, "Public Notes");
    assert_ne!(web_app_content::prelude::APP_STYLESHEET, "");
  }

  #[test]
  fn vault_api_types_follow_the_export_hierarchy() {
    // Entry payloads moved to `api`; the trait and its future alias stay.
    let _: Option<crate::content::VaultFuture<()>> = None;
    let _: Option<crate::content::__internal::prelude::VaultFuture<()>> = None;
    let _: Option<crate::content::prelude::ContentVaultFuture<()>> = None;
    let _: Option<crate::__internal::prelude::VaultFuture<()>> = None;
    let _: Option<crate::prelude::ContentVaultFuture<()>> = None;
    let _: Option<crate::ContentVaultFuture<()>> = None;
  }
}
