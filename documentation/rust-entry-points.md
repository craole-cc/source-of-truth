# Rust Entry-Point Check

The [published Rust entry-point rule](../library/public/rules/rust/entry-points.md) keeps `lib.rs`, `main.rs`, and
`mod.rs` focused on module wiring and orchestration. `build/check-rust-entry-points.py` checks item kinds and source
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
nix develop -c python3 build/check-rust-entry-points.py target/doc/<crate_name>.json
nix develop -c python3 build/check-error-exports.py target/doc/<crate_name>.json
```

Replace `<package>` with the Cargo package name and `<crate_name>` with its library crate name, using underscores in
place of hyphens. If `CARGO_TARGET_DIR` is set, use that directory's `doc/` instead. These checks are opt-in for an
individual crate and do not inspect cfg-disabled code. The error-export check verifies names only; the error rule's
types, source preservation, and diagnostics still require tests and review.
