#!/bin/sh
#DOC Remove Rust build artifacts when requested.
set -eu
: "${PRJ_ROOT:?PRJ_ROOT is not set; load the project environment first}"
case ${1:-} in
--cargo)
  [ "$#" -eq 1 ] || {
    printf '%s\n' 'Usage: .clean --cargo' >&2
    exit 2
  }
  cd "${PRJ_ROOT}"
  exec cargo clean
  ;;
--help | -h | '') printf '%s\n' 'Usage: .clean --cargo' ;;
*)
  printf '%s\n' 'Usage: .clean --cargo' >&2
  exit 2
  ;;
esac
