//! Crate-root configuration for exports in native Rust modules.

mod config;
mod generate;
mod scan;

pub(crate) use {
  config::Config,
  generate::expand,
};
