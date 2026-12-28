//! Creates or clones a vault repository and persists its selected location.

mod config;
mod git;
mod model;
mod operations;
mod provider;

#[cfg(test)]
pub(crate) use operations::setup_vault_blocking_with_override;
pub(crate) use operations::{
  validate_name,
  validate_remote_url,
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
  },
  operations::{
    normalize_vault_setup_path,
    preview_vault_adoption,
    preview_vault_adoption_with_snapshot,
    setup_vault,
    validate_vault_config_outside,
  },
};
