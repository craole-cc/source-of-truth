//! Bounded selectors for rules and skills in a vault.
#![deny(missing_docs)]

macros::export_tree! {
  root = "src/lib.rs",
  prefix = "selector",
  merge = true,
  module_aliases = true,
  overrides {}
}

/// Typed errors returned by selector operations.
pub mod error;
/// Project-aware selection and verification of rule entries.
#[allow(missing_docs)]
pub mod rules;
/// Skill, memory, and unscoped metadata selection.
#[allow(missing_docs)]
pub mod skills;

macros::export_module!(manual => pub use crate::error::{Error, Report, Result};);

/// Names used to implement the selector crate.
pub mod __internal {
  /// Shared imports and generated contextual exports for implementation modules.
  pub mod prelude {
    macros::export_module!(crate, internal);
    pub(crate) use {
      crate::{
        error::{
          Error,
          Result,
        },
        rules::fields::{
          Fields,
          Scope,
        },
      },
      base64::{
        Engine,
        engine::general_purpose::STANDARD,
      },
      macros::export_module,
      regex::Regex,
      serde_json::{
        Map,
        Value,
        json,
      },
      std::{
        collections::{
          BTreeMap,
          HashMap,
          HashSet,
        },
        fs::{
          self,
          File,
        },
        io::{
          self,
          Read,
        },
        path::{
          Component,
          Path,
          PathBuf,
        },
        result::Result as StdResult,
        sync::LazyLock,
      },
    };
  }
}

/// Public, context-qualified aliases for the selector API.
pub mod prelude {
  crate::__export_module!(crate, public);
  pub use crate::{
    Error as SelectorError,
    Report as SelectorReport,
    Result as SelectorResult,
  };
}

pub use {
  crate::__internal::prelude as _prelude,
  prelude::*,
};

#[cfg(test)]
mod tests {
  use {
    super::*,
    crate::__internal::prelude::{
      Engine,
      STANDARD,
      Value,
    },
    std::{
      fs,
      path::PathBuf,
      sync::atomic::{
        AtomicUsize,
        Ordering,
      },
    },
  };

  struct Vault(PathBuf);

  impl Vault {
    fn new() -> Self {
      static NEXT: AtomicUsize = AtomicUsize::new(0);
      let path = std::env::temp_dir().join(format!(
        "selectors-{}-{}",
        std::process::id(),
        NEXT.fetch_add(1, Ordering::Relaxed),
      ));
      fs::create_dir(&path).expect("create isolated test vault");
      Self(path)
    }

    fn write(&self, relative: &str, bytes: &[u8]) -> PathBuf {
      let path = self.0.join(relative);
      fs::create_dir_all(path.parent().expect("entry parent")).expect("create entry directories");
      fs::write(&path, bytes).expect("write test entry");
      path
    }
  }

  impl Drop for Vault {
    fn drop(&mut self) {
      let _ = fs::remove_dir_all(&self.0);
    }
  }

  #[test]
  fn generated_module_and_crate_paths_resolve() {
    let _: Option<rules::select::Request<'_>> = None;
    let _: Option<rules::__internal::prelude::SelectRequest<'_>> = None;
    let _: Option<rules::prelude::RulesSelectRequest<'_>> = None;
    let _: Option<__internal::prelude::RulesSelectRequest<'_>> = None;
    let _: Option<prelude::SelectorRulesSelectRequest<'_>> = None;
    let _: Option<SelectorRulesSelectRequest<'_>> = None;
    let _: Option<skills::select::SelectionRequest<'_>> = None;
    let _: Option<skills::prelude::SkillsSelectSelectionRequest<'_>> = None;
    let _: Option<SelectorError> = None;
  }

  #[test]
  fn rule_catalog_preserves_source_bytes() {
    let vault = Vault::new();
    let source = b"---\r\nid: rule-sample\r\ntype: rule\r\nlifecycle: draft\r\nsummary: Draft\r\n---\r\nbody\xff\r\n";
    let entry = vault.write("public/rules/sample.md", source);
    let map = vault.write("rule-projects.json", b"{}");
    let catalog = rules::run(&rules::select::Request {
      vault: &vault.0,
      map: &map,
      project: None,
      language: None,
      source_path: None,
      task: None,
      limit: 50,
      catalog: true,
    })
    .expect("capture rule catalog");
    let relative = entry.strip_prefix(&vault.0).expect("relative path").to_string_lossy();
    let selected = catalog
      .as_array()
      .expect("catalog array")
      .iter()
      .find(|record| record["path"] == relative.as_ref())
      .expect("catalog entry");
    let captured = STANDARD
      .decode(selected["source"].as_str().expect("encoded source"))
      .expect("decode source");
    assert_eq!(captured, source);
  }

  #[test]
  fn skill_catalog_preserves_source_bytes() {
    let vault = Vault::new();
    let source =
      b"---\r\nid: skill-draft\r\ntype: skill\r\nvisibility: public\r\nlifecycle: active\r\nstatus: draft\r\n---\r\nbody\xff\r\n";
    let entry = vault.write("public/skills/draft.md", source);
    let catalog = skills::catalog_bytes(&vault.0).expect("capture skill catalog");
    let records: Value = serde_json::from_slice(&catalog).expect("catalog JSON");
    let relative = entry.strip_prefix(&vault.0).expect("relative path").to_string_lossy();
    let selected = records
      .as_array()
      .expect("catalog array")
      .iter()
      .find(|record| record["path"] == relative.as_ref())
      .expect("catalog entry");
    let captured = STANDARD
      .decode(selected["source_bytes"].as_str().expect("encoded source"))
      .expect("decode source");
    assert_eq!(captured, source);
  }

  #[test]
  fn filesystem_io_cause_is_available_through_error_source() {
    let error = Error::Filesystem {
      operation: "read",
      path: PathBuf::from("project-map.json"),
      source: std::io::Error::other("fixture I/O failure"),
    };
    assert!(
      std::error::Error::source(&error).is_some_and(<dyn std::error::Error + 'static>::is::<std::io::Error>),
      "filesystem cause should remain available",
    );
  }

  #[test]
  fn project_map_parse_cause_is_available_through_error_source() {
    let vault = Vault::new();
    let map = vault.write("invalid-map.json", b"{ invalid JSON }");
    let error = rules::run(&rules::select::Request {
      vault: &vault.0,
      map: &map,
      project: None,
      language: None,
      source_path: None,
      task: None,
      limit: 50,
      catalog: true,
    })
    .expect_err("invalid map should fail");

    assert!(matches!(error, Error::Map { .. }));
    assert!(
      std::error::Error::source(&error).is_some_and(<dyn std::error::Error + 'static>::is::<serde_json::Error>),
      "JSON parser cause should remain available",
    );
  }
}
