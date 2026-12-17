#!/bin/sh
set -eu
script_dir=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd -P)
# Warm the public projection helper so per-case budgets measure verification,
# not a cold build.
cargo build --quiet -p content --bin public-files
python3 -B "${script_dir}/test_prepare_public_generation.py"
