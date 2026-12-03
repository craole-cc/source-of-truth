#!/bin/sh
#DOC Check the Rust workspace and formatting.
set -eu

: "${PRJ_ROOT:?PRJ_ROOT is not set; source build/env.sh first}"
: "${PRJ_SCRIPTS:=${PRJ_BUILDIR:-${PRJ_ROOT}/build}}"

cd "${PRJ_ROOT}"
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
nix fmt -- --fail-on-change
"${PRJ_SCRIPTS}/validate-vault.sh"
python3 "${PRJ_SCRIPTS}/check-rules-budget.py"
