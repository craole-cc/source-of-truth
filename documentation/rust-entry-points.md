# Rust Entry-Point Check

The [published Rust entry-point rule](../library/public/rules/rust/entry-points.md) keeps `lib.rs`, `main.rs`, and
`mod.rs` focused on module wiring and orchestration. `build/check-rust-entry-points.py` checks item kinds and source
spans from rustdoc JSON. It rejects implementation items in those files, except for the binary crate root's direct
`main` function in `main.rs`. A binary may instead re-export `main` from an implementation module.

The checker deliberately allows orchestration in the binary `main` body, including calls, sequential steps, error
propagation, and control flow. Rustdoc JSON does not expose enough body structure to distinguish orchestration from
application logic reliably. The checker therefore does not claim to prove that `main` is small; review that boundary
against the published rule. Its findings cover only the cfg configuration selected when rustdoc JSON was generated.

Run `tests/check-rust-entry-points.sh` for synthetic library, binary, and nested-module fixtures. The binary fixtures
cover a direct orchestration wrapper, a `main` re-export, rejection of local helper functions in `main.rs`, and
rejection of a nested `main.rs` function that happens to be named `main`.
