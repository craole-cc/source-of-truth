---
id: rule-rust-record-integrity
type: rule
title: Rust record integrity
created: 2026-12-01
modified: 2026-12-01
author: manual
source_tool: codex
visibility: public
lifecycle: active
tags: [rust, rules]
scope: {languages: [rust]}
summary: Validate and safely publish stored records.
always: false
version: 1
---

Validate IDs before constructing paths. Validate requests before writing. Keep
schema versions explicit and check decoded records, including filename/ID
agreement. Report damaged records by path rather than silently skipping them.

Write complete records to exclusively created hidden temporary files. Publish
new records without replacing existing records. Distinguish publication from
cleanup: a cleanup failure after successful publication must not claim that
nothing was stored. Never delete another operation's files.

Follow the guarantee required by the operation: editable setup replacement and
immutable task creation have different publication semantics. Do not claim crash
durability merely because publication is atomic.
