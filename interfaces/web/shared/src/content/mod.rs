include!("app.rs");
include!("connect.rs");
include!("home.rs");
include!("notes.rs");
include!("theme.rs");
include!("vault_search.rs");
include!("vault_search_api.rs");

pub mod __internal {
  pub mod prelude {
    pub use super::super::{
      VaultAdoptionPreview,
      VaultFuture,
      VaultSearch,
      VaultSetupOutcome,
      VaultSetupRequest,
      VaultSetupSource,
      VaultSetupStatus,
      app as app_content,
      home as home_content,
      notes as notes_content,
      theme as theme_content,
      vault_search as vault_search_content,
    };
  }
}

pub mod prelude {
  pub use super::__internal::prelude::{
    VaultAdoptionPreview as ContentVaultAdoptionPreview,
    VaultFuture as ContentVaultFuture,
    VaultSearch as ContentVaultSearch,
    VaultSetupOutcome as ContentVaultSetupOutcome,
    VaultSetupRequest as ContentVaultSetupRequest,
    VaultSetupSource as ContentVaultSetupSource,
    VaultSetupStatus as ContentVaultSetupStatus,
    app_content as web_app_content,
    home_content as web_home_content,
    notes_content as web_notes_content,
    theme_content as web_theme_content,
    vault_search_content as web_vault_search_content,
  };
}
