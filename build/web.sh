#!/bin/sh
#DOC Open the local app in a browser or stop the unified application.
set -eu

: "${PRJ_ROOT:?PRJ_ROOT is not set; load the project environment first}"

exec \
  cargo run --quiet --locked \
  --manifest-path "${PRJ_ROOT}/Cargo.toml" \
  -p xtask --bin web -- "$@"
