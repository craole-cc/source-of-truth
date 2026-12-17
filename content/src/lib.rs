//! The vault's *use* layer (D10, architecture.md §2.7): contracts over
//! markdown content and the flag-based public projection.
//!
//! Boundary: this crate reads or writes markdown, vault, and git data. It
//! depends one-way on `api` (the visibility vocabulary) and, once settings
//! are needed, `configuration`; neither depends back. Environment and config
//! resolution stay in `configuration`; authorization stays in `api`;
//! orchestration stays in `engine`.

pub mod frontmatter;
pub mod projection;
