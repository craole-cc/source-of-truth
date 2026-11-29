#!/bin/sh
#DOC Run the landing page
set -eu
: "${PRJ_ROOT:?PRJ_ROOT is not set; source .build/env.sh first}"
: "${PRJ_SCRIPTS:=${PRJ_BUILDIR:-${PRJ_ROOT}/.build}}"
export PRJ_SCRIPTS
# shellcheck disable=SC1091
. "${PRJ_SCRIPTS}/serve.sh"
web_owner_file="$(serve_registry web).notes"
web_stop_notes() {
  [ -f "$web_owner_file" ] || return 0
  web_notes_pid=$(awk -F= '$1 == "PID" {print $2; exit}' "$web_owner_file")
  web_notes_identity=$(awk -F= '$1 == "IDENTITY" {print $2; exit}' "$web_owner_file")
  if serve_read notediscovery && [ "$SERVE_PID" = "$web_notes_pid" ] &&
    [ "$SERVE_IDENTITY" = "$web_notes_identity" ]; then
    serve_stop notediscovery
  fi
  rm -f "$web_owner_file"
}
serve_cleanup_hook() {
  web_stop_notes
}
web_stop() {
  serve_stop web
  web_stop_notes
}
[ "$#" -le 1 ] || {
  printf '%s\n' 'web: too many arguments' >&2
  exit 2
}
case ${1:-} in
--help)
  printf 'Usage: web.sh [--restart | --stop | --help]\n'
  exit 0
  ;;
--stop)
  web_stop
  exit 0
  ;;
--restart | '')
  if [ -f "$(serve_registry web)" ] || [ -f "$web_owner_file" ]; then
    web_stop
  fi
  ;;
*)
  printf 'Usage: web.sh [--restart | --stop | --help]\n' >&2
  exit 2
  ;;
esac
if [ "${SOT_NOTES_URL+x}" != x ]; then
  if ! serve_running notediscovery; then
    # PORT belongs to the web server; let NoteDiscovery select its own port.
    (
      unset PORT
      exec "${PRJ_SCRIPTS}/notediscovery.sh"
    ) &
    web_notes_child=$!
    trap 'kill "$web_notes_child" 2>/dev/null || :; web_stop_notes' EXIT
    web_wait=0
    while :; do
      if serve_read notediscovery && [ "$SERVE_PID" = "$web_notes_child" ]; then
        mkdir -p "${web_owner_file%/*}"
        printf 'PID=%s\nIDENTITY=%s\n' "$SERVE_PID" "$SERVE_IDENTITY" >"$web_owner_file"
        if serve_group_matches && port_busy "$SERVE_PORT"; then break; fi
      fi
      if ! serve_alive "$web_notes_child" || [ "$web_wait" -ge 300 ]; then
        printf '%s\n' 'web: NoteDiscovery failed to start' >&2
        exit 1
      fi
      web_wait=$((web_wait + 1))
      sleep 0.1
    done
    trap 'web_stop_notes' EXIT
  fi
  SOT_NOTES_URL=$SERVE_URL
  export SOT_NOTES_URL
fi
# Read the same default used by the configuration crate.
web_default=$(awk '/^[[:space:]]*\[workspace.metadata.server\]/ {section=1; next} section && /^[[:space:]]*\[/ {exit} section && /^[[:space:]]*port[[:space:]]*=/ {sub(/^[^=]*=[[:space:]]*/, ""); sub(/[[:space:]#].*/, ""); print; exit}' "${PRJ_ROOT}/Cargo.toml")
PORT=$(serve_pick_port "${PORT:-$web_default}" "${PORT:-}")
SOT_SERVER_PORT=$PORT
export PORT SOT_SERVER_PORT
cd "${PRJ_ROOT}"
serve_run web "$PORT" "http://127.0.0.1:$PORT/" -- cargo run -p sot-web-topcoat
