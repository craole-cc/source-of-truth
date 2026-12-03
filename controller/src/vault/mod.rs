const MAX_QUERY_BYTES: usize = 512;
const MAX_PATH_BYTES: usize = 1024;
const MAX_RESULTS: usize = 50;
const MAX_ENTRY_BYTES: usize = 2_000_000;
const MAX_SELECTION_RESULT_BYTES: usize = 8_192;

mod broker;
mod connect;
mod mcp;
mod rules;
mod service;
pub mod setup;
mod setup_service;
mod skills;
mod snapshot;
mod working;

pub use {
  service::VaultService,
  setup_service::SetupService,
};
