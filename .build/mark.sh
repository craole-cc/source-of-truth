#!/bin/sh
#DOC Commit and push a checkpoint when the working tree is dirty.
set -eu
: "${PRJ_ROOT:?PRJ_ROOT is not set; source .build/env.sh first}"
: "${PRJ_SCRIPTS:=${PRJ_BUILDIR:-${PRJ_ROOT}/.build}}"
cd "$PRJ_ROOT"
if [ -n "$(git status --porcelain)" ]; then
  exec "$PRJ_SCRIPTS/commit.sh" "$@"
fi
printf '%s\n' 'Working tree clean; no checkpoint needed.'
