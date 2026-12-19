---
id: rule-sot-diagnostics
type: rule
title: Source of Truth diagnostics
created: 2026-12-15
modified: 2026-12-15
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [rust, rules, diagnostics, logging]
scope: {projects: [source-of-truth], languages: [rust]}
summary: Project specifics for tracing, miette, and redaction.
always: false
version: 1
---

Project specifics on top of rule-rust-error-module, rule-rust-diagnostics, and rule-rust-readable-code.

## Logging

A tool's own output (for example the JSON `select-skills` prints for its caller) is not a diagnostic. Errors leave
`main` as a returned `miette::Result`, not through `eprintln!`. Existing `println!` and `eprintln!` diagnostics in
`sot_engine/` are a known defect to migrate when touched.

## Errors

- Declare `miette` in the workspace without `fancy`; only `interfaces/cli` enables it.
- Text attached to a diagnostic (`#[source_code]`) is a redacted copy: secret-like spans masked, offsets preserved.
- Snippets and labels never cross the public broker or MCP boundary; render only code and message there.
- A binary whose output another program reads installs a machine-readable miette handler, not the fancy one.
- The `macros/procedural` crate keeps `syn::Error` spans; see rule-rust-prelude-macros.
- `clippy::map_err_ignore` does not catch errors flattened into strings (`err_ctx`, `to_string`, `format!("{error}")`,
  `miette!("{error}")`). Review for them.
