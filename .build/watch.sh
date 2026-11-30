#!/bin/sh
#DOC Watch application sources and restart the web app on changes.
set -eu
: "${PRJ_ROOT:?PRJ_ROOT is not set; source .build/env.sh first}"
: "${PRJ_SCRIPTS:=${PRJ_BUILDIR:-${PRJ_ROOT}/.build}}"
export PRJ_SCRIPTS
case ${1:-} in
--help | -h)
  printf '%s\n' 'Usage: .watch' 'Restart .web when application source files change.'
  exit 0
  ;;
'') ;;
*)
  printf '%s\n' 'Usage: .watch' >&2
  exit 2
  ;;
esac
command -v watchexec >/dev/null 2>&1 || {
  printf '%s\n' 'watch: watchexec is required' >&2
  exit 1
}
cd "${PRJ_ROOT}"
exec watchexec --restart --shell=none --stop-signal SIGTERM --stop-timeout 15s \
  --debounce 300ms --exts rs,toml,lock,css,sh \
  --watch controller --watch interfaces --watch configuration --watch macros --watch Cargo.toml --watch Cargo.lock \
  --watch "${PRJ_SCRIPTS}/web.sh" --watch "${PRJ_SCRIPTS}/serve.sh" --watch "${PRJ_SCRIPTS}/notediscovery.sh" \
  -- "${PRJ_SCRIPTS}/web.sh" --headless
