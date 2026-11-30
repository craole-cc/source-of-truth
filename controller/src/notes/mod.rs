mod config;
mod server;
pub use {
  config::{
    enabled,
    notes_config,
    read_settings,
    setting,
  },
  server::start_notes,
};
