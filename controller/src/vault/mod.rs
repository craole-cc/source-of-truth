const MAX_QUERY_BYTES: usize = 512;
const MAX_PATH_BYTES: usize = 1024;
const MAX_RESULTS: usize = 50;
const MAX_ENTRY_BYTES: usize = 2_000_000;

mod broker;
mod connect;
mod mcp;
mod rules;
mod service;
pub mod setup;
mod setup_service;
mod snapshot;
mod working;

pub use {
  service::VaultService,
  setup_service::SetupService,
};
