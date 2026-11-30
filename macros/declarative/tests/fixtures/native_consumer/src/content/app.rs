use crate::__internal::prelude::*;

pub const TITLE: &str = "Source of Truth";
pub const FROM_FILE: &str = include_str!("asset.txt");
pub fn title() -> SharedString {
  TITLE.into()
}

export_module!(content::app);
