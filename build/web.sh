#!/bin/sh
#DOC Open the local app in a browser or stop the unified application.
set -eu
: "${PRJ_ROOT:?PRJ_ROOT is not set; source build/env.sh first}"
cd "${PRJ_ROOT}"
case ${1:-} in
--service)
  shift
  exec "${PRJ_ROOT}/build/web-service.sh" "$@"
  ;;
--help)
  printf '%s\n' 'Usage: .web [--restart | --browser | --headless [--tailscale] | --stop | --service [enable [--tailscale] | disable | status] | --help]'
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
'') exec cargo run --locked -- --open ;;
*)
  exec cargo run --locked -- --open "$@"
  ;;
esac
