use crate::__internal::prelude::*;

#[cfg(any())]
pub const DISABLED: &str = "hidden";
#[cfg(target_os = "windows")]
pub const WINDOWS_ONLY: &str = "windows";
#[cfg(target_os = "linux")]
pub const LINUX_ONLY: &str = "linux";
#[cfg(test)]
pub const TEST_ONLY: &str = "enabled";
pub const TITLE: &str = "Source of Truth";
pub const FROM_FILE: &str = include_str!("asset.txt");
#[must_use]
pub fn title() -> SharedString {
  TITLE.into()
}

export_module!(content::app);
