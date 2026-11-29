#!/bin/sh
#DOC Run the web app and restart it when sources change.
set -eu
: "${PRJ_ROOT:?PRJ_ROOT is not set; source .build/env.sh first}"
: "${PRJ_SCRIPTS:=${PRJ_BUILDIR:-${PRJ_ROOT}/.build}}"
export PRJ_SCRIPTS
exec "${PRJ_SCRIPTS}/watch.sh" "$@"
