---
id: rule-rust-core
type: rule
title: Rust Core Rules
created: 2026-12-01
modified: 2026-12-13
author: manual
source_tool: codex
visibility: public
lifecycle: active
tags: [rust, rules]
scope: {languages: [rust]}
summary: Load scoped rules for all Rust work.
always: true
version: 3
---

Keep entry points focused on orchestration: rule-rust-entry-points.

Rule IDs identify entries. Search for each ID and use the matching result's path when reading through the broker.

Use one typed error module: rule-rust-error-module.

Carry causes, codes, and source spans in errors: rule-rust-diagnostics.

Route imports through the crate prelude: rule-rust-imports.

Keep scoped preludes and contextual exports: rule-rust-preludes.

Write clear, responsible code: rule-rust-readable-code and rule-rust-code-organization.

Follow rule-rust-record-integrity, rule-rust-testing, rule-rust-documentation, and rule-rust-formatting-and-checks.
