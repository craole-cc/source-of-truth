//! Strict parser and comparator for prepared public Markdown notes.
//!
//! This is the runtime home of the public mirror content contract: source and
//! prepared Markdown are parsed under the same bounded YAML rules, prepared
//! notes may differ from their sources only by the line-ending normalizations
//! the observed writer performs plus one generated `permalink` field, and every
//! permalink in a snapshot must be classifiable and unique. The comparison is
//! limited to CRLF-to-LF normalization and one trailing LF, and every source
//! permalink in a snapshot must be classifiable and unique.
//!
//! The module was previously staged under `xtask` as the contract's test-side
//! replacement while the public archive runtime still called the Python
//! verifier; the verifier port now consumes it directly.

mod common;
mod contract;
mod document;
mod error;
mod frontmatter;
mod value;

pub use self::{
  contract::{
    SampleAudit,
    audit_sample_vault,
    compare_markdown,
    expected_permalink,
    register_permalink,
    source_permalink,
  },
  error::{
    Error,
    Report,
    Result,
  },
};
