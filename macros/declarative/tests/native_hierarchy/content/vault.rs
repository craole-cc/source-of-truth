use crate::__internal::prelude::*;

pub struct Error;

#[cfg(test)]
pub const ENABLED: bool = true;

#[cfg(any())]
pub const DISABLED: bool = false;

export_module!(content::vault);
