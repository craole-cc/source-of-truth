#!/bin/sh
#DOC Apply Clippy's suggested Rust fixes.
set -eu
: "${PRJ_ROOT:?PRJ_ROOT is not set; source .build/env.sh first}"
cd "${PRJ_ROOT}"
exec cargo clippy --fix --workspace --all-targets --locked "$@"
