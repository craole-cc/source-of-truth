#!/bin/sh
#DOC Commit and push a checkpoint when the working tree is dirty.
set -eu
: "${PRJ_ROOT:?PRJ_ROOT is not set; load the project environment first}"
: "${PRJ_SCRIPTS:=${PRJ_BUILDIR:-${PRJ_ROOT}/build}}"
cd "${PRJ_ROOT}"
git_status=$(git status --porcelain) || exit 1
if [ -n "${git_status}" ]; then
  exec "${PRJ_SCRIPTS}/commit.sh" "$@"
fi
printf '%s\n' 'Working tree clean; no checkpoint needed.'
