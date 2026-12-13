---
id: rule-rust-error-module
type: rule
title: Rust error module
created: 2026-12-01
modified: 2026-12-13
author: manual
source_tool: codex
visibility: public
lifecycle: active
tags: [rust, rules]
scope: {languages: [rust]}
summary: Use one contextual error module per crate.
always: false
version: 5
---

Give each crate its own `Error` and `Result` types, defined with `Report<T>` in `error/core.rs` and exported from
`error.rs`. Use diagnostic reports at binary and framework adapter boundaries. Use `thiserror` for error definitions
and `miette` for diagnostics.
Include useful context in error variants and preserve the underlying source when available. Re-export the types at the
crate root.

How causes, codes, and source spans are carried: rule-rust-diagnostics. A procedural-macro crate is the one exception:
its errors wrap `syn::Error` so compiler diagnostics keep their spans (rule-rust-prelude-macros).

Each crate has `error.rs` exporting exactly `Result`, `Error`, and `Report` (thiserror and miette).
Keep implementation modules and helper preludes private to the crate. Resolve re-exports from their actual module:
inside a nested module, `self` refers to that nested module, not its parent. Check the intended public API and compile
the crate before reporting it complete.

To check the export names mechanically, run `cargo rustdoc --lib -- -Z unstable-options --output-format json
--document-private-items` using the project's pinned Rust toolchain. Then run the project's error-export checker on
`target/doc/<crate_name>.json`, replacing hyphens in the crate name with underscores. For a non-default Cargo target
directory, use its `doc/` directory. The check rejects public glob exports because it cannot verify their names
reliably. It checks export names only, not their types, origins, or diagnostics. Run it for each new library crate;
report failures and do not silently substitute a different toolchain. If the project provides no checker, or the
checker cannot run, say so and review the exports by hand.

Each crate has one public error enum. Name it for what the crate operates on:
internally `Error`, exported as `TaskError`, `BotError` and so on.
Rule violations, filesystem failures, and decoding failures are all variants of
that one enum. Do not split validation errors from operation errors into
separate public types, so callers import one error and match one enum.

Keep the enum organized by file. An enum's variants cannot span files, so they
stay together in `error/core.rs`. Behavior around them lives in sibling files as
`impl Error` blocks, one concern per file: classifying filesystem failures in
`files.rs`, building rule-violation errors in `validation.rs`. Do not name a
file `io.rs`, which reads as `std::io`. If one enum becomes unwieldy, nest a
private enum and wrap it in a transparent variant rather than exposing a second
public error.

Derive `thiserror::Error` and `miette::Diagnostic`. Diagnostic codes are
prefixed with the crate (`tasks::not_found`) and identify the variant, help
text tells the caller how to recover, and source errors preserve the cause.
Because the enum holds `io::Error` and similar, it cannot derive `Clone` or
`PartialEq`; tests assert with `matches!`.

Filesystem errors carry the affected path and operation context. Convert errors
at boundaries without throwing away useful causes inside the reusable crate.
Use descriptive variants instead of a generic string for every failure.

Each crate defines `pub type Result<T> = StdResult<T, Error>;` in `error/core.rs` beside the enum, so signatures read
`Result<T>` and never repeat the error type. The crate's `__internal::prelude` exposes `Error`, `Result`, `Report`, and
`StdResult`; use `StdResult` on the rare function that needs a different error type. The public `prelude` exposes a
descriptive alias, such as
`TaskResult` or `BotResult`. Library operations return the typed `Result`. Define
`pub type Report<T> = MietteResult<T>;` beside `Error` and `Result` in each crate. For binaries and framework adapters,
convert to `Report` at the boundary. Keep diagnostic reports out of library operation signatures and use named variants
for failures those operations can produce.
