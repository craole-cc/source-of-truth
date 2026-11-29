#!/bin/sh
#DOC Verify project script directory environment aliases.
set -eu
source_root=$(CDPATH='' cd "$(dirname "$0")/.." && pwd -P)
test_base=$(mktemp -d)
trap 'rm -rf "$test_base"' EXIT HUP INT TERM
scripts_dir="${test_base}/scripts with spaces"
mkdir -p "${scripts_dir}"
cp "${source_root}/.build/env.sh" "${source_root}/.build/print.sh" "${scripts_dir}/"
printf '%s\n' '#!/bin/sh' 'exit 0' >"${scripts_dir}/toolchain.sh"
# The child shell must expand its own environment.
# shellcheck disable=SC2016
env -u PRJ_SCRIPTS -u PRJ_PREFIX PRJ_ROOT="${test_base}" PRJ_BUILDIR="${scripts_dir}" \
  sh -c '. "$PRJ_BUILDIR/env.sh"; [ "$PRJ_SCRIPTS" = "$PRJ_BUILDIR" ]' >/dev/null 2>&1
# shellcheck disable=SC2016
env -u PRJ_PREFIX PRJ_ROOT="${test_base}" PRJ_SCRIPTS="${scripts_dir}" PRJ_BUILDIR="${test_base}/ignored" \
  sh -c '. "$PRJ_SCRIPTS/env.sh"; [ "$PRJ_SCRIPTS" = "$PRJ_BUILDIR" ]' >/dev/null 2>&1
printf '%s\n' 'script directory aliases and precedence: passed'
