---
id: rule-sot-verification
type: rule
title: Source of Truth verification
created: 2026-12-15
modified: 2026-12-15
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [rust, rules, verification]
scope: {projects: [source-of-truth], languages: [rust]}
summary: Checks to run and report before calling Rust work complete.
always: false
version: 1
---

Extends rule-rust-formatting-and-checks and rule-rust-testing for this repository.

Before reporting code complete, run the applicable build, behavior tests, formatter, and Clippy in the declared
environment. Confirm that the intended formatter configuration applies, including in a throwaway crate; report any
check that could not run or failed. A checker named below that has no Rust implementation yet counts as unable to
run; report it, do not substitute the Python original.

For a new Rust library crate:

- Generate rustdoc JSON with private items using the pinned toolchain, then run
  `cargo run -p sot-xtask --bin check-error-exports --`, `cargo run -p sot-xtask --bin check-rust-public-prelude --`,
  and `cargo run -p sot-xtask --bin check-rust-entry-points --` against it.
- Review any import exception against the published rule and give its reason; a checker cannot establish whether the
  exception is justified.
- Include tests that exercise the intended module, internal-prelude, public-prelude, and crate-root API paths.
- Run Clippy with `-D clippy::map_err_ignore` and test that available underlying errors remain accessible as sources.
  Review justified exceptions; the lint does not detect every way an error source can be lost.
- Review implementation files for qualified dependency paths that bypass the crate prelude, and check the public
  prelude's contextual error, report, and result names. See `notes/internal/docs/rust-path-review.md` for a supplemental
  Clippy check.
- Run `cargo rustc --lib -- -D missing_docs` to check public documentation.
- Keep module helper preludes crate-private and exercise their paths in crate-local tests.

For the Rust testing rule, also review the test target's shared `common` helper and prelude. The imports rule calls
for grouped imports and re-exports; the authoritative pinned formatter collapses single-item groups, so accept its
output. These details are not covered by the rustdoc checkers.
