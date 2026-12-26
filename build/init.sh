#!/bin/sh
#DOC Refresh the project command shortcuts.
set -eu
: "${PRJ_ROOT:?PRJ_ROOT is not set; load the project environment first}"
cargo run -q --locked --manifest-path "${PRJ_ROOT}/Cargo.toml" -p xtask --bin dev-env -- generate
printf '%s\n' 'Project shortcuts refreshed.'
