#!/bin/sh
#DOC Watch application sources and restart the web app on changes.
set -eu
: "${PRJ_ROOT:?PRJ_ROOT is not set; load the project environment first}"
: "${PRJ_SCRIPTS:=${PRJ_BUILDIR:-${PRJ_ROOT}/build}}"
export PRJ_SCRIPTS
case ${1:-} in
--help | -h)
  printf '%s\n' 'Usage: .watch [--headless]' 'Open the local app and restart it when application sources change.'
  exit 0
  ;;
'') set -- ;;
--headless) [ "$#" -eq 1 ] || exit 2 ;;
*)
  printf '%s\n' 'Usage: .watch [--headless]' >&2
  exit 2
  ;;
esac
command -v watchexec >/dev/null 2>&1 || {
  printf '%s\n' 'watch: watchexec is required' >&2
  exit 1
}
cd "${PRJ_ROOT}"
exec watchexec --restart --shell=none --stop-signal SIGTERM --stop-timeout 15s \
  --debounce 300ms --exts rs,toml,lock,css,js,sh \
  --watch controller --watch interfaces --watch configuration --watch macros --watch assets/styles \
  --watch Cargo.toml --watch Cargo.lock \
  --watch "${PRJ_SCRIPTS}/web.sh" --watch "${PRJ_ROOT}/xtask/src/bin/serve.rs" --watch "${PRJ_SCRIPTS}/notediscovery.sh" \
  -- "${PRJ_SCRIPTS}/web.sh" "$@"
