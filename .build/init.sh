#!/bin/sh
#DOC Refresh the project command shortcuts.
set -eu
: "${PRJ_ROOT:?PRJ_ROOT is not set; source .build/env.sh first}"
: "${PRJ_SCRIPTS:=${PRJ_BUILDIR:-${PRJ_ROOT}/.build}}"
export PRJ_SCRIPTS
PRJ_ENV_QUIET=1
export PRJ_ENV_QUIET
# shellcheck disable=SC1091
. "${PRJ_SCRIPTS}/env.sh"
printf '%s\n' 'Project shortcuts refreshed.'
