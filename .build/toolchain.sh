#!/bin/sh
#DOC Read project toolchain metadata and defaults.
set -eu

: "${PRJ_ROOT:?PRJ_ROOT is not set; source .build/env.sh first}"

exec cargo run --quiet --locked \
  --manifest-path "${PRJ_ROOT}/configuration/Cargo.toml" \
  --bin toolchain -- "$@"
