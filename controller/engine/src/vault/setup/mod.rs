//! Creates or clones a vault repository and persists its selected location.

mod config;
mod git;
mod model;
mod operations;
mod provider;

#[cfg(test)]
pub use operations::{
  setup_vault_blocking_with_override,
  sync_vault_blocking,
};
pub use {
  config::{
    probe_vault_setup,
    save_vault_config,
    save_vault_config_with_seed,
    selected_vault_path,
    validate_vault_config_name,
    vault_seed_default,
  },
  model::{
    VaultAdoptionPreview,
    VaultSetupOutcome,
    VaultSetupRequest,
    VaultSetupSource,
    VaultSetupState,
    VaultSyncOutcome,
    VaultSyncPhase,
  },
  operations::{
    normalize_vault_setup_path,
    offer_setup_prefill,
    offered_setup_prefill,
    preview_vault_adoption,
    preview_vault_adoption_with_snapshot,
    setup_vault,
    sync_vault,
    validate_name,
    validate_remote_url,
    validate_vault_config_outside,
  },
};
