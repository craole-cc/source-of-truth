const MAX_QUERY_BYTES: usize = 512;
const MAX_PATH_BYTES: usize = 1024;
const MAX_RESULTS: usize = 50;
const MAX_ENTRY_BYTES: usize = 2_000_000;
const MAX_SELECTION_RESULT_BYTES: usize = 8_192;

use crate::__internal::prelude::*;

mod broker;
mod connect;
mod mcp;
#[cfg(target_os = "linux")]
mod openbot_grant;
#[cfg(target_os = "linux")]
mod openbot_management;
mod public_generation;
mod public_manifest;
mod public_stager;
#[cfg(test)]
mod public_stager_tests;
mod public_verifier;
#[cfg(test)]
mod public_verifier_tests;
#[cfg(target_os = "linux")]
#[allow(dead_code)]
mod public_session_client;
#[cfg(target_os = "linux")]
#[allow(dead_code)]
mod public_session_config;
#[cfg(target_os = "linux")]
#[allow(dead_code)]
mod public_session_helper;
mod process_entry;
#[cfg(target_os = "linux")]
#[allow(dead_code)]
mod public_session_owner;
#[cfg(target_os = "linux")]
#[allow(dead_code)]
mod public_session_prepare;
#[cfg(all(test, target_os = "linux"))]
#[allow(dead_code)]
mod public_session_fixture;
#[cfg(all(test, target_os = "linux"))]
#[allow(dead_code)]
mod public_session_prepare_e2e;
#[cfg(target_os = "linux")]
#[allow(dead_code)]
pub(crate) mod public_session_supervisor;
#[cfg(target_os = "linux")]
#[allow(dead_code)]
mod public_session_transport;
mod relay;
mod rules;
mod seed;
mod service;
pub mod setup;
mod setup_service;
mod skills;
mod skills_api;
mod snapshot;
mod starter_manifest;
mod validation;

/// Install the embedded starter set without replacing existing entries.
///
/// # Errors
/// Returns an error when the vault cannot be inspected or an entry cannot be installed safely.
pub fn seed_starter_vault(path: &Path) -> Result<(usize, usize)> {
  seed::install(path)
}

pub use skills_api::{
  OwnerSkillVisibility,
  materialize_owner_skill_bundle,
  materialize_owner_skill_bundle_with_refresh,
  materialize_skill_bundle,
  materialize_skill_bundle_with_refresh,
};

#[cfg(target_os = "linux")]
export_module!(manual => pub use {
  broker::{
    PublicMcpBroker,
    PublicMcpBrokerConfig,
    PublicMcpBrokerStartError,
  },
  public_generation::{
    PublicArchiveSpec,
    PublicVerifierRuntime,
  },
  public_session_config::PublicServingRuntimePaths,
};);

export_module!(manual => pub use {
  connect::{
    InstallCredential,
    client_action,
    client_status,
    mint_connection_token,
    stable_mcp_launcher,
  },
  relay::mcp_relay_main,
  public_session_helper::{HELPER_ROUTE, helper_main},
  public_session_owner::SUPERVISOR_ROUTE,
  public_session_prepare::{PREPARATION_ROUTE, preparation_main},
  public_session_supervisor::supervisor_main,
  public_verifier::{VERIFIER_ROUTE, verifier_main},
  public_stager::stager_main as prepare_public_generation_main,
  service::VaultService,
  setup_service::SetupService,
};);
