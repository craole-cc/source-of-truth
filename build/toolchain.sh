#!/bin/sh
#DOC Read project toolchain metadata and defaults.
set -eu

: "${PRJ_ROOT:?PRJ_ROOT is not set; load the project environment first}"

exec \
  cargo run --quiet --locked \
  --manifest-path "${PRJ_ROOT}/configuration/Cargo.toml" \
  --bin toolchain -- "$@"
