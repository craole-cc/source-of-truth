#!/bin/sh
set -eu
script_dir=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd -P)
repo=$(CDPATH='' cd -- "${script_dir}/.." && pwd -P)
cargo test --quiet --manifest-path "${repo}/Cargo.toml" -p sot-xtask --bin check-rust-api --locked
