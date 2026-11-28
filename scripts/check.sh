#!/bin/sh
#DOC Check the Rust workspace and formatting. Requires PRJ_ROOT (set by env.sh).
set -eu

: "${PRJ_ROOT:?PRJ_ROOT is not set; source scripts/env.sh first}"

cd "${PRJ_ROOT}"
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
nix fmt -- --fail-on-change
"$PRJ_ROOT/scripts/validate-vault.sh"
