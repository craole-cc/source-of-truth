---
id: rule-rust-testing
type: rule
title: Rust testing
created: 2026-12-01
modified: 2026-12-13
author: manual
source_tool: codex
visibility: public
lifecycle: active
tags: [rust, rules]
scope: {languages: [rust]}
summary: Test behavior by concern with isolated fixtures.
always: false
version: 3
---

The `tasks/` reference crate lives outside this repo.

Follow `tasks/tests/store/main.rs`: one integration-test target split into
`create`, `listing`, `validation`, `corruption`, and `concurrency` files with a
shared `common` helper. Use isolated temporary stores, synthetic data, and
cleanup limited to resources the test owns.

Test public behavior and failure guarantees: round trips, duplicate protection,
malformed records, deterministic listing, and concurrent publication. Keep small
unit tests beside private helpers when appropriate. Never use personal records
or the owner's actual store as automated fixtures.

For a new operation, include tests for its meaningful success and failure behavior. Run them in the declared project
environment and report failures; generating code without tests does not establish its behavior.

Assert errors with `matches!` on the variant, or compare `Diagnostic::code()`; never assert on message text.

Define each test target's shared imports as `pub mod prelude` in its `main.rs`: re-export `common::*`, the crate's
public `prelude`, and the `std` items the tests share. Every file in the target, `common.rs` included, begins with
`use super::prelude::*;`. Check API paths at each intended module, internal-prelude, public-prelude, and crate-root
scope.

Unit tests beside private helpers use `use super::*;`, since private items are
not in the crate prelude. Test-only shared imports belong in
`__internal::prelude` behind `#[cfg(test)]`.
