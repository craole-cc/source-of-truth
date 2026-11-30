#!/bin/sh
#DOC Open the local app in a browser or stop the unified application.
set -eu
: "${PRJ_ROOT:?PRJ_ROOT is not set; source .build/env.sh first}"
cd "${PRJ_ROOT}"
case ${1:-} in
--help)
  printf '%s\n' 'Usage: .web [--restart | --browser | --headless | --stop | --help]'
  exit 0
  ;;
--stop)
  [ "$#" -eq 1 ] || exit 2
  exec cargo run --locked -- "$1"
  ;;
--restart)
  [ "$#" -eq 1 ] || exit 2
  exec cargo run --locked -- --open --restart
  ;;
--browser)
  [ "$#" -eq 1 ] || exit 2
  exec cargo run --locked -- --open --restart --browser
  ;;
--headless)
  [ "$#" -eq 1 ] || exit 2
  exec cargo run --locked -- --restart
  ;;
'') exec cargo run --locked -- --open --restart ;;
*)
  printf '%s\n' 'Usage: .web [--restart | --browser | --headless | --stop | --help]' >&2
  exit 2
  ;;
esac
