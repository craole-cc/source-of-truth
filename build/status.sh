#!/bin/sh
#DOC Show Git status, optionally fetching the remote first.
set -eu
: "${PRJ_ROOT:?PRJ_ROOT is not set; load the project environment first}"
cd "${PRJ_ROOT}"
case ${1:-} in
--fetch)
  git fetch --quiet
  shift
  ;;
--help | -h)
  printf '%s\n' 'Usage: .status [--fetch] [--verbose]'
  exit 0
  ;;
*) ;;
esac
case ${1:-} in
--verbose | -v)
  shift
  exec git status "$@"
  ;;
*) exec git status --short --branch "$@" ;;
esac
