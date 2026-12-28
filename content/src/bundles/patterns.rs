//! Regular expressions shared by the bundle validators.
//!
//! Python uses `re.fullmatch`, so every check here anchors at both ends. Every
//! pattern is a compile-time constant, which lets the cache hand out guarded
//! compiled expressions and keep the scan cheap.
use {
  crate::__internal::prelude::*,
  regex::Regex,
  std::sync::{
    LazyLock,
    Mutex,
  },
};

fn compiled(pattern: &'static str) -> Regex {
  static CACHE: LazyLock<Mutex<BTreeMap<&'static str, Regex>>> = LazyLock::new(Default::default);
  CACHE
    .lock()
    .expect("pattern cache is not poisoned")
    .entry(pattern)
    .or_insert_with(|| Regex::new(pattern).expect("validator patterns are valid"))
    .clone()
}

pub fn full_match(pattern: &'static str, text: &str) -> bool {
  compiled(pattern)
    .find(text)
    .is_some_and(|found| found.start() == 0 && found.end() == text.len())
}

pub const SKILL_NAME: &str = r"[a-z0-9]+(?:-[a-z0-9]+)*\z";
pub const SKILL_ID: &str = r"skill-[a-z0-9]+(?:-[a-z0-9]+)*\z";
pub const ENTRY_ID: &str = r"[a-z][a-z0-9]*(?:-[a-z0-9]+)*\z";
pub const DATE: &str = r"[0-9]{4}-[0-9]{2}-[0-9]{2}\z";
pub const SOURCE_VERSION: &str = r"[0-9a-f]{40}\z";
pub const URL_SCHEME: &str = r"[A-Za-z][A-Za-z0-9+.-]*\z";

#[cfg(test)]
mod tests {
  use super::*;

  #[test]
  fn full_match_anchors_both_ends() {
    assert!(full_match(SKILL_ID, "skill-bundle-name"));
    assert!(!full_match(SKILL_ID, "xskill-name"));
    assert!(full_match(SKILL_ID, "skill-name-x"));
    assert!(full_match(SKILL_NAME, "skill-01"));
    assert!(!full_match(SKILL_NAME, "Skill-01"));
    assert!(full_match(ENTRY_ID, "entry-one"));
    assert!(!full_match(ENTRY_ID, "1entry"));
    assert!(full_match(SOURCE_VERSION, &"a".repeat(40)));
  }
}
