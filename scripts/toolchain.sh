#!/bin/sh
#DOC Read project toolchain metadata and defaults. Requires PRJ_ROOT.
set -eu

: "${PRJ_ROOT:?PRJ_ROOT is not set; source scripts/env.sh first}"

exec cargo run --quiet --locked \
  --manifest-path "${PRJ_ROOT}/Cargo.toml" \
  --package configuration --bin toolchain -- "$@"
