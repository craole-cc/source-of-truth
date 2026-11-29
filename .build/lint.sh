#!/bin/sh
#DOC Run Clippy and the Nix flake checks.
set -eu
: "${PRJ_ROOT:?PRJ_ROOT is not set; source .build/env.sh first}"
cd "${PRJ_ROOT}"
cargo clippy --workspace --all-targets --locked -- -D warnings
exec nix flake check --no-write-lock-file "$@"
