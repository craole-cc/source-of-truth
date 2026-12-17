---
id: fact-rust-entry-points
type: fact
title: Rust Entry-Point Check
created: 2026-12-15
modified: 2026-12-15
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [documentation]
---

# Rust Entry-Point Check

The [published Rust entry-point rule](../notes/public/rules/rust/entry-points.md) keeps `lib.rs`, `main.rs`, and
`mod.rs` focused on module wiring and orchestration. `check-rust-entry-points` checks item kinds and source
spans from rustdoc JSON. It rejects implementation items in those files, except for the binary crate root's direct
`main` function in `main.rs`. A binary may instead re-export `main` from an implementation module.

The checker deliberately allows orchestration in the binary `main` body, including calls, sequential steps, error
propagation, and control flow. Rustdoc JSON does not expose enough body structure to distinguish orchestration from
application logic reliably. The checker therefore does not claim to prove that `main` is small; review that boundary
against the published rule. Its findings cover only the cfg configuration selected when rustdoc JSON was generated.

Run `nix develop -c sh tests/check-rust-entry-points.sh` and `nix develop -c sh tests/check-error-exports.sh` from this
checkout to check the tools against synthetic rustdoc output. The fixtures accept valid entry-point wiring and reject
implementation in `lib.rs`, a missing or inline `error` module, and extra error exports. Binary fixtures cover a
direct orchestration wrapper, a `main` re-export, local helper functions in `main.rs`, and a nested `main.rs` function
that happens to be named `main`.

For an individual workspace library, generate rustdoc JSON with private items using the pinned toolchain, then check it:

```sh
nix develop -c cargo rustdoc -p <package> --lib -- -Z unstable-options --output-format json --document-private-items
nix develop -c cargo run -p xtask --bin check-rust-entry-points -- target/doc/<crate_name>.json
nix develop -c cargo run -p xtask --bin check-error-exports -- target/doc/<crate_name>.json
```

Replace `<package>` with the Cargo package name and `<crate_name>` with its library crate name, using underscores in
place of hyphens. If `CARGO_TARGET_DIR` is set, use that directory's `doc/` instead. These commands are useful when
checking one crate directly; the workspace driver below runs the same checks for every library target. They do not
inspect cfg-disabled code. The error-export check verifies names only; the error rule's types, source preservation,
and diagnostics still require tests and review.

Run `cargo run -p xtask --bin check-rust-api --locked` from the declared Nix development environment to check every workspace library
target, including `rlib`, `dylib`, `cdylib`, `staticlib`, and procedural-macro outputs. The driver discovers workspace
members and crate types from Cargo metadata, generates private-item rustdoc JSON with the pinned toolchain, and applies
the entry-point, error-export, and public-prelude checkers. It removes stale JSON before generation, honors Cargo's
reported target directory, and fails if generation, artifact discovery, or any checker fails. `build/check.sh` runs
this driver as part of the project check, and
`cargo test -p xtask --bin check-rust-api` covers its target selection and command construction without building or
testing the workspace.

The driver has no per-crate skip list and does not convert checker findings into exceptions. Findings require review
against each target's actual API constraints before they are treated as rule violations. The checkers identify
procedural-macro targets from their root macro items: the entry-point check permits those required root definitions,
the error-export check does not count public children of a private error module as external exports, and the
public-prelude check reviews crate-root and ancestor-local internal imports without requiring an ordinary public
module prelude. For proc-macro roots it also checks direct private imports in `lib.rs`, while allowing the internal
prelude glob. A grouped `use { ... }` statement counts as the first import when it includes the prelude glob, in
keeping with the pinned formatter's grouped-import layout. These target-aware rules are covered by
`tests/check-rust-proc-macro.sh`; they do not suppress unrelated root logic or other findings. An internal-prelude
path must be rooted at the crate, current module, or an ancestor module; a dependency path with the same suffix does
not satisfy the import check.
The driver does not check binary targets, compile cfg-disabled code, or establish semantic behavior that rustdoc JSON
cannot expose. It also does not replace the prescribed review of error sources, public API types, test-target
preludes, or qualified imports that the path checker cannot detect.
