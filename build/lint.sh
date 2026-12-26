#!/bin/sh
#DOC Run Clippy and the Nix flake checks.
set -eu
: "${PRJ_ROOT:?PRJ_ROOT is not set; load the project environment first}"
cd "${PRJ_ROOT}"
cargo clippy --workspace --all-targets --locked -- -D warnings
exec nix flake check --no-write-lock-file "$@"
