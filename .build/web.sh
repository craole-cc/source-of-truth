#!/bin/sh
#DOC Start or restart the unified application.
set -eu
: "${PRJ_ROOT:?PRJ_ROOT is not set; source .build/env.sh first}"
cd "${PRJ_ROOT}"
case ${1:-} in
--help)
  printf '%s\n' 'Usage: .web [--restart | --stop | --help]'
  exit 0
  ;;
--stop | --restart)
  [ "$#" -eq 1 ] || exit 2
  exec cargo run --locked -- "$1"
  ;;
'') exec cargo run --locked -- --restart ;;
*)
  printf '%s\n' 'Usage: .web [--restart | --stop | --help]' >&2
  exit 2
  ;;
esac
