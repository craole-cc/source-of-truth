#!/bin/sh
set -eu
script_dir=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd -P)
repo=$(CDPATH='' cd -- "${script_dir}/.." && pwd -P)
# Public generation staging runs in-process; its contract suite is the Rust
# stager tests (case-for-case ports of the retired test_prepare_public_generation.py).
cargo test --quiet --manifest-path "${repo}/Cargo.toml" -p engine --lib public_stager --locked
