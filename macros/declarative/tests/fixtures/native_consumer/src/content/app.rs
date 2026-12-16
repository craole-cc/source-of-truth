use crate::__internal::prelude::*;

pub const TITLE: &str = "Example Vault";
pub const FROM_FILE: &str = include_str!("asset.txt");
pub fn title() -> SharedString {
  TITLE.into()
}

export_module!(content::app);
