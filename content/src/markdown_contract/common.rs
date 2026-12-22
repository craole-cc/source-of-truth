//! Limits shared by the contract modules.

pub use super::error::{
  Error,
  Result,
};

/// Maximum frontmatter size in bytes, matching the Python contract.
pub const MAX_FRONTMATTER_BYTES: usize = 256 * 1024;
/// Maximum YAML nodes in one frontmatter document.
pub const MAX_YAML_NODES: usize = 10_000;
/// Maximum YAML collection nesting depth.
pub const MAX_YAML_DEPTH: usize = 32;
/// Basic Memory project bound to generated permalinks by default.
pub const DEFAULT_PROJECT: &str = "sot-fixtures";
