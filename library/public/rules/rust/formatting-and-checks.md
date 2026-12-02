---
id: rule-rust-formatting-and-checks
type: rule
title: Rust formatting and checks
created: 2026-12-01
modified: 2026-12-01
author: manual
source_tool: codex
visibility: public
lifecycle: active
tags: [rust, rules]
scope: {languages: [rust]}
summary: Follow the declared Rust formatter and report checks.
always: false
enforced_by: [rustfmt, clippy]
version: 3
---

The repository's `.rustfmt.toml` is authoritative for mechanical formatting:
two-space indentation, 120-column maximum, and vertical grouped imports.
Options left commented out in that file are not requirements; they use the
pinned formatter's defaults. Use the declared Nix environment and formatter
rather than hand-normalising style differently.

When a throwaway crate is outside the repository, copy the repository's `.rustfmt.toml` into that crate before running
the pinned formatter. A successful `cargo fmt --check` without the intended configuration does not verify this style.

Run focused tests and Clippy for the affected crate, plus workspace Clippy when applicable. Report actual commands
and outcomes; compilation, HTTP checks, browser acceptance, and deployment are
separate evidence. Contributors and coding agents should read this guide before
new work and preserve the owner's existing changes.
