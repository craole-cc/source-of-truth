#!/bin/sh
#DOC Stage and verify a public Git generation without starting Basic Memory.
set -eu

: "${PRJ_ROOT:?PRJ_ROOT is not set; source build/env.sh first}"

exec \
	cargo run --quiet --locked \
	--manifest-path "${PRJ_ROOT}/controller/engine/Cargo.toml" \
	--bin prepare-public-generation -- "$@"
