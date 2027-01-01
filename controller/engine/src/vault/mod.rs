use crate::__internal::prelude::export_module;

mod broker;
mod connect;
mod limits;
mod mcp;
#[cfg(target_os = "linux")]
mod openbot_grant;
#[cfg(target_os = "linux")]
mod openbot_management;
mod process_entry;
mod proposals;
mod public_generation;
mod public_manifest;
#[cfg(target_os = "linux")]
#[allow(dead_code)]
mod public_session_client;
#[cfg(target_os = "linux")]
#[allow(dead_code)]
mod public_session_config;
#[cfg(all(test, target_os = "linux"))]
#[allow(dead_code)]
mod public_session_fixture;
#[cfg(target_os = "linux")]
#[allow(dead_code)]
mod public_session_helper;
#[cfg(target_os = "linux")]
#[allow(dead_code)]
mod public_session_owner;
#[cfg(target_os = "linux")]
#[allow(dead_code)]
mod public_session_prepare;
#[cfg(all(test, target_os = "linux"))]
#[allow(dead_code)]
mod public_session_prepare_e2e;
#[cfg(target_os = "linux")]
#[allow(dead_code)]
pub mod public_session_supervisor;
#[cfg(target_os = "linux")]
#[allow(dead_code)]
mod public_session_transport;
mod public_stager;
#[cfg(test)]
mod public_stager_tests;
mod public_verifier;
#[cfg(test)]
mod public_verifier_tests;
mod relay;
mod rules;
mod seed;
mod service;
pub mod setup;
mod setup_service;
mod skills;
mod skillsapi;
mod snapshot;
mod starter_manifest;
mod validation;

pub use {
  limits::{
    MAX_ENTRY_BYTES,
    MAX_PATH_BYTES,
    MAX_QUERY_BYTES,
    MAX_RESULTS,
    MAX_SELECTION_RESULT_BYTES,
  },
  seed::seed_starter_vault,
  skillsapi::{
    OwnerSkillVisibility,
    materialize_owner_skill_bundle,
    materialize_owner_skill_bundle_with_refresh,
    materialize_skill_bundle,
    materialize_skill_bundle_with_refresh,
  },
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
  proposals::{
    ProposalService,
    SubmitProposal,
  },
  service::VaultService,
  setup_service::SetupService,
};);
