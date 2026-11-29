#!/bin/sh
#DOC Format project files with the configured formatters.
set -eu
: "${PRJ_ROOT:?PRJ_ROOT is not set; source .build/env.sh first}"
cd "${PRJ_ROOT}"
exec nix fmt -- --no-cache "$@"
