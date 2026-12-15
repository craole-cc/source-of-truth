#!/bin/sh
#DOC Run the Rust public mirror content contract tests in the declared Nix environment.
set -eu
source_root=$(CDPATH='' cd "$(dirname "$0")/.." && pwd -P)
exec cargo test --locked --manifest-path "${source_root}/Cargo.toml" -p sot-xtask --bin public-mirror-content-contract --test public_mirror_content_contract
