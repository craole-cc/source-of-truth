---
id: rule-rust-readable-code
type: rule
title: Rust readable code
created: 2026-12-01
modified: 2026-12-01
author: manual
source_tool: codex
visibility: public
lifecycle: active
tags: [rust, rules]
scope: {languages: [rust]}
summary: Write explicit and readable Rust.
always: false
version: 1
---

Use descriptive snake_case functions and fields, PascalCase types, and
SCREAMING_SNAKE_CASE constants. Prefer guard clauses and early returns for
invalid input. Separate logical steps with blank lines. Use `?` for propagation
and small named helpers for repeated mechanics.

Derive only the traits a type needs. Use `#[must_use]` for query values where
ignoring the result is likely a mistake. Use explicit struct fields where that
matches the reference code and formatter. Do not add clever indirection to save
one straightforward expression.

Log diagnostics with `tracing` macros (`trace!`, `debug!`, `info!`, `warn!`,
`error!`). Do not use `println!` or `eprintln!` for application diagnostics;
they bypass structured logging and are incompatible with the broker's tracing
subscriber setup. Prefer `warn!`/`error!` for recoverable failures and
`error!` for terminal errors.
