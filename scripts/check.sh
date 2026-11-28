#!/bin/sh
#DOC Check the Rust workspace and formatting.
set -eu
root=$(CDPATH="" cd -- "$(dirname -- "$0")/.." && pwd)
cd "$root"
cargo test --workspace --locked
cargo clippy --workspace --all-targets --locked -- -D warnings
nix fmt -- --fail-on-change
