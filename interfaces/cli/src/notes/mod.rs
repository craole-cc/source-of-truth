mod config;
mod server;
pub(crate) use {
  config::{
    enabled,
    notes_config,
    read_settings,
    setting,
  },
  server::start_notes,
};
