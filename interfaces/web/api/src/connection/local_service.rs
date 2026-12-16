use crate::__internal::prelude::*;
export_module!(connection::local_service);

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Phase {
  Unsupported,
  Disabled,
  Enabled,
  Active,
  Failed,
}

#[derive(Clone, Debug, Eq, PartialEq)]
pub struct Status {
  pub phase: Phase,
  pub enabled: bool,
  pub active: bool,
  pub detail: String,
}
