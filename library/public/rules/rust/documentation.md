---
id: rule-rust-documentation
type: rule
title: Rust documentation
created: 2026-12-01
modified: 2026-12-01
author: manual
source_tool: codex
visibility: public
lifecycle: active
tags: [rust, rules]
scope: {languages: [rust]}
summary: Document behavior, invariants, and limits.
always: false
version: 1
---

Use `//!` for module responsibilities and `///` for public types, fields, and
operations. Explain invariants, side effects, failure behavior, and limitations.
Comments should explain why, not narrate obvious syntax. Keep documentation
claims aligned with implemented behavior.
