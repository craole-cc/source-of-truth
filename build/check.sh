#!/bin/sh
#DOC Check the Rust workspace and formatting.
set -eu

: "${PRJ_ROOT:?PRJ_ROOT is not set; load the project environment first}"
: "${PRJ_SCRIPTS:=${PRJ_BUILDIR:-${PRJ_ROOT}/build}}"

cd "${PRJ_ROOT}"
cargo run --quiet -p xtask --bin check-brand --locked
cargo fmt --all -- --check
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo run --quiet -p xtask --bin check-rust-api --locked
nix fmt -- --fail-on-change
cargo run --quiet -p xtask --bin validate-vault --locked
cargo run --quiet -p xtask --bin check-rules-budget --locked
