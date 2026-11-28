#!/bin/sh
#DOC Read project toolchain metadata and defaults.
set -eu
root=$(CDPATH="" cd -- "$(dirname -- "$0")/.." && pwd)
exec cargo run --quiet --locked --manifest-path "$root/Cargo.toml" --package configuration --bin toolchain -- "$@"
