mod config;
mod server;

pub use exports::prelude;

#[sot_macros::prelude(exports(configure as configure_notes, initialize as initialize_notes))]
mod exports {
  pub use super::{
    config::configure,
    server::initialize,
  };
}
