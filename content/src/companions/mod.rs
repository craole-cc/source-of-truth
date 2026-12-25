//! Companion-disclosure checks: exact full bodies and substantial excerpts of
//! private skill companions must never reach public output.
//!
//! Rust port of the retired `build/check-skill-companion-bodies.py`, kept
//! message-compatible with its output contract; the CLI wrapper lives in the
//! `xtask` `check-skill-companion-bodies` bin. The Python original is deleted.

mod checker;
mod error;
mod matcher;

pub(crate) use checker::check;
pub use {
  checker::run,
  error::{
    Error,
    Result,
  },
  matcher::{
    Match,
    Matcher,
    normalize_private,
  },
};
