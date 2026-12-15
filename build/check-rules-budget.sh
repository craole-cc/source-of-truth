#!/bin/sh
#DOC Check the always-on rule budget in the selected vault.
set -eu

script_dir=$(CDPATH='' cd "$(dirname "$0")" && pwd -P)
project_root=${PRJ_ROOT:-$(dirname "${script_dir}")}
project_root=$(CDPATH='' cd "${project_root}" && pwd -P)
toolchain_root=$(dirname "${script_dir}")
vault_root=$(PRJ_ROOT="${toolchain_root}" "${script_dir}/toolchain.sh" vault-root "${project_root}")
exec cargo run --quiet --manifest-path "${toolchain_root}/Cargo.toml" -p sot-xtask --bin check-rules-budget --locked -- --library "${vault_root}"
