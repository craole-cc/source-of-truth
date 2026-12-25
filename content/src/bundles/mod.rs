//! Skill-bundle validation: the walk, scan, and CLI contract of
//! `build/validate-skill-bundles.py` (kept until its public-session payload
//! retires in Phase 3), running in-process.
//!
//! Port parity notes, in addition to the per-module decisions:
//! - `json.rs` keeps Python's JSON acceptance set except one documented edge:
//!   Python's `json` decodes lone-surrogate escapes into strings, which then
//!   fail at `.encode("utf-8")`; this port rejects them at parse time with
//!   `metadata.sot must contain valid JSON` instead of the codec message.
//! - The walk timer mirrors the Python scan budget (five seconds at directory
//!   granularity); the CLI's external five-second kill is not reproduced.

mod error;
mod frontmatter;
pub(crate) mod json;
mod path;
mod patterns;
mod scan;
mod url;

pub use {
  error::{
    Error,
    Result,
  },
  scan::{
    Record,
    owner_records,
    public_records,
    run,
    run_code,
    scan,
    scan_all,
  },
};
