const MAX_QUERY_BYTES: usize = 512;
const MAX_PATH_BYTES: usize = 1024;
const MAX_RESULTS: usize = 50;
const MAX_ENTRY_BYTES: usize = 2_000_000;
const MAX_SELECTION_RESULT_BYTES: usize = 8_192;

use crate::__internal::prelude::*;

mod broker;
mod connect;
mod mcp;
mod public_generation;
#[cfg(target_os = "linux")]
#[allow(dead_code)]
mod public_session_client;
#[cfg(target_os = "linux")]
#[allow(dead_code)]
mod public_session_config;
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
mod public_session_transport;
mod rules;
mod seed;
mod service;
pub mod setup;
mod setup_service;
mod skills;
mod snapshot;
mod starter_manifest;
mod working;

/// Install the embedded starter set without replacing existing entries.
///
/// # Errors
/// Returns an error when the vault cannot be inspected or an entry cannot be installed safely.
pub fn seed_starter_vault(path: &Path) -> StdResult<(usize, usize), String> {
  seed::install(path)
}

/// Materialize one active public skill from the broker into a new bundle directory.
///
/// # Errors
/// Returns an error when the broker response is invalid, a resource does not match its
/// manifest digest, or the destination cannot be published safely.
pub async fn materialize_skill_bundle(launcher: &Path, name: &str, destination: &Path) -> Result<PathBuf> {
  let launcher = launcher.to_path_buf();
  let name = name.to_owned();
  let destination = destination.to_path_buf();
  spawn_blocking(move || skills::materialize_public_skill_bundle(&launcher, &name, &destination))
    .await
    .map_err(|error| Error::SkillMaterialization(format!("materialization worker failed: {error}")))?
    .map_err(Error::SkillMaterialization)
}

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
  service::VaultService,
  setup_service::SetupService,
};);
