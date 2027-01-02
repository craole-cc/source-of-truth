include!("app.rs");
include!("connect.rs");
include!("home.rs");
include!("ledger.rs");
include!("notes.rs");
include!("theme.rs");
include!("vault_samples.rs");
include!("vault_search.rs");
include!("vault_search_api.rs");

pub mod __internal {
  pub mod prelude {
    pub use super::super::{
      CollaboratorSession,
      CreatedInvite,
      GrantSummary,
      InviteSummary,
      ProposalOverview,
      RedeemedInvite,
      VaultAdoptionPreview,
      VaultFuture,
      VaultSearch,
      VaultSetupOutcome,
      VaultSetupPrefill,
      VaultSetupRequest,
      VaultSetupSource,
      VaultSetupStatus,
      VaultSyncOutcome,
      VaultSyncPhase,
      VaultSyncStatus,
      app as app_content,
      home as home_content,
      ledger as ledger_content,
      notes as notes_content,
      theme as theme_content,
      vault_samples as vault_samples_content,
      vault_search as vault_search_content,
    };
  }
}

pub mod prelude {
  pub use super::__internal::prelude::{
    CollaboratorSession as ContentCollaboratorSession,
    CreatedInvite as ContentCreatedInvite,
    GrantSummary as ContentGrantSummary,
    InviteSummary as ContentInviteSummary,
    ProposalOverview as ContentProposalOverview,
    RedeemedInvite as ContentRedeemedInvite,
    VaultAdoptionPreview as ContentVaultAdoptionPreview,
    VaultFuture as ContentVaultFuture,
    VaultSearch as ContentVaultSearch,
    VaultSetupOutcome as ContentVaultSetupOutcome,
    VaultSetupPrefill as ContentVaultSetupPrefill,
    VaultSetupRequest as ContentVaultSetupRequest,
    VaultSetupSource as ContentVaultSetupSource,
    VaultSetupStatus as ContentVaultSetupStatus,
    VaultSyncOutcome as ContentVaultSyncOutcome,
    VaultSyncPhase as ContentVaultSyncPhase,
    VaultSyncStatus as ContentVaultSyncStatus,
    app_content as web_app_content,
    home_content as web_home_content,
    ledger_content as web_ledger_content,
    notes_content as web_notes_content,
    theme_content as web_theme_content,
    vault_samples_content as web_vault_samples_content,
    vault_search_content as web_vault_search_content,
  };
}
