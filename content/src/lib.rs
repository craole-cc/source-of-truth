//! The vault's *use* layer (D10, architecture.md §2.7): contracts over
//! markdown content and the flag-based public projection.
//!
//! Boundary: this crate reads or writes markdown, vault, and git data. It
//! depends one-way on `api` (the visibility vocabulary) and, once settings
//! are needed, `configuration`; neither depends back. Environment and config
//! resolution stay in `configuration`; authorization stays in `api`;
//! orchestration stays in `engine`.
#![deny(missing_docs)]

macros::export_tree! {
  root = "src/lib.rs",
  prefix = "content",
  merge = true,
  module_aliases = true,
  overrides {}
}

/// Skill-bundle validation and scan orchestration (§2.7).
#[allow(missing_docs)]
pub mod bundles;
/// Companion-disclosure checks against private skill bodies (§2.7).
#[allow(missing_docs)]
pub mod companions;
/// Three-way (diff3) merge for save reconciliation (§3.6).
#[allow(missing_docs)]
pub mod diff3;
/// Crate-wide error type grouping each submodule's failures.
#[allow(missing_docs)]
pub mod error;
/// Frontmatter contract: strict parsing down to the publication fields.
#[allow(missing_docs)]
pub mod frontmatter;
/// Strict parser and comparator for prepared public Markdown notes.
#[allow(missing_docs)]
pub mod markdown_contract;
/// Flag-based selection and staging of the public projection (§2.3).
#[allow(missing_docs)]
pub mod projection;
/// Vault-wide entry validation: the `validate-vault` contract (§2.7).
#[allow(missing_docs)]
pub mod validate;
/// Read/edit/save/delete over the local Markdown files (§2.7).
#[allow(missing_docs)]
pub mod working;

/// Names used to implement the content crate.
pub mod __internal {
  /// Shared imports and generated contextual exports for implementation modules.
  pub mod prelude {
    macros::export_module!(crate, internal);
    pub use std::{
      collections::{
        BTreeMap,
        HashMap,
        HashSet,
      },
      fmt,
      io,
      path::{
        Path,
        PathBuf,
      },
      result::Result as StdResult,
    };
  }
}

/// Public, context-qualified aliases for the content API.
pub mod prelude {
  crate::__export_module!(crate, public);
}

pub use {
  crate::__internal::prelude as _prelude,
  prelude::*,
};
