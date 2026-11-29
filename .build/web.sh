#!/bin/sh
#DOC Run the landing page
set -eu
: "${PRJ_ROOT:?PRJ_ROOT is not set; source .build/env.sh first}"
# shellcheck disable=SC1091
. "${PRJ_ROOT}/.build/serve.sh"
case ${1:-} in
--help)
  printf 'Usage: web.sh [--restart | --stop | --help]\n'
  exit 0
  ;;
--stop)
  serve_stop web
  exit 0
  ;;
--restart) serve_stop web ;;
'') ;;
*)
  printf 'Usage: web.sh [--restart | --stop | --help]\n' >&2
  exit 2
  ;;
esac
[ "$#" -le 1 ] || {
  printf '%s\n' 'web: too many arguments' >&2
  exit 2
}
if serve_running web; then
  printf 'already running: %s (pid %s)\n' "$SERVE_URL" "$SERVE_PID"
  exit 0
fi
if [ "${SOT_NOTES_URL+x}" != x ]; then
  if serve_running notediscovery; then
    SOT_NOTES_URL=$SERVE_URL
    export SOT_NOTES_URL
  else
    printf '%s\n' 'Start public notes with .notediscovery.'
  fi
fi
# Read the same default used by the configuration crate.
web_default=$(awk '/^[[:space:]]*\[workspace.metadata.server\]/ {section=1; next} section && /^[[:space:]]*\[/ {exit} section && /^[[:space:]]*port[[:space:]]*=/ {sub(/^[^=]*=[[:space:]]*/, ""); sub(/[[:space:]#].*/, ""); print; exit}' "${PRJ_ROOT}/Cargo.toml")
PORT=$(serve_pick_port "${PORT:-$web_default}" "${PORT:-}")
SOT_SERVER_PORT=$PORT
export PORT SOT_SERVER_PORT
cd "${PRJ_ROOT}"
serve_run web "$PORT" "http://127.0.0.1:$PORT/" -- cargo run -p sot-web-topcoat
