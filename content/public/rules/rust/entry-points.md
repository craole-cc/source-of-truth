---
id: rule-rust-entry-points
type: rule
title: Rust entry points
created: 2026-12-01
modified: 2026-12-01
author: manual
source_tool: codex
visibility: public
lifecycle: active
tags: [rust, rules]
scope: {languages: [rust]}
summary: Keep crate and module entry points focused on orchestration.
always: false
version: 1
---

Keep crate roots small. `lib.rs` and `main.rs` declare modules, arrange imports and re-exports, and define preludes. Put
implementation and tests in focused modules. A binary can import its `main` function from its implementation module.

`main.rs`, `lib.rs`, and `mod.rs` hold no logic, only orchestration: module declarations, imports, re-exports, and
preludes.
