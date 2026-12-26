#!/bin/sh
#DOC Run the web app, optionally watching for changes.
set -eu
: "${PRJ_ROOT:?PRJ_ROOT is not set; load the project environment first}"
: "${PRJ_SCRIPTS:=${PRJ_BUILDIR:-${PRJ_ROOT}/build}}"
export PRJ_SCRIPTS
case ${1:-} in
-w | --watch)
  shift
  exec "${PRJ_SCRIPTS}/watch.sh" "$@"
  ;;
-h | --help)
  printf '%s\n' 'Usage: .run [--watch | --stop | --help]'
  exit 0
  ;;
*) exec "${PRJ_SCRIPTS}/web.sh" "$@" ;;
esac
