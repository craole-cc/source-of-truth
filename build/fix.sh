#!/bin/sh
#DOC Apply Clippy's suggested Rust fixes.
set -eu
: "${PRJ_ROOT:?PRJ_ROOT is not set; load the project environment first}"
cd "${PRJ_ROOT}"
exec cargo clippy --fix --workspace --all-targets --locked "$@"
