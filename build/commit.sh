#!/bin/sh
#DOC Stage all changes, commit with a message, and push.
set -eu
: "${PRJ_ROOT:?PRJ_ROOT is not set; load the project environment first}"
if [ "$#" -eq 0 ] || [ "${1:-}" = --help ]; then
  printf '%s\n' 'Usage: .commit COMMIT MESSAGE' 'Stages all changes, commits them, and pushes the current branch.'
  [ "$#" -gt 0 ] && exit 0
  exit 2
fi
cd "${PRJ_ROOT}"
git add --all
git commit -m "$*"
exec git push
