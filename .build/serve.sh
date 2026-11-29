#!/bin/sh
# Shared foreground server lifecycle helpers.

port_busy() {
  if command -v ss >/dev/null 2>&1; then
    if _port_listeners=$(ss -ltnH "sport = :$1" 2>/dev/null); then
      [ -n "$_port_listeners" ]
      return $?
    fi
  fi
  if command -v nc >/dev/null 2>&1; then
    nc -z 127.0.0.1 "$1" >/dev/null 2>&1
  elif command -v python3 >/dev/null 2>&1; then
    python3 - "$1" <<'PYCODE'
import socket
import sys
with socket.socket() as sock:
    sock.settimeout(1)
    sys.exit(0 if sock.connect_ex(("127.0.0.1", int(sys.argv[1]))) == 0 else 1)
PYCODE
  else
    if [ "${_port_warning:-0}" != 1 ]; then
      printf '%s\n' 'warning: ss, nc, and python3 are unavailable; assuming ports are free' >&2
      _port_warning=1
    fi
    return 1
  fi
}

port_holder() {
  _holder=''
  if command -v ss >/dev/null 2>&1; then
    _holder=$(ss -ltnpH "sport = :$1" 2>/dev/null | awk 'match($0, /users:\(\(.*/) {print substr($0, RSTART); exit}')
  fi
  printf '%s\n' "${_holder:-unknown process}"
}

serve_registry() {
  printf '%s/run/%s.env\n' "${PRJ_CACHE:-${PRJ_ROOT:?}/.cache}" "$1"
}

# Read only the fields we write, without evaluating registry contents as shell code.
serve_read() {
  _serve_file=$(serve_registry "$1")
  [ -f "$_serve_file" ] || return 1
  SERVE_PID=$(awk -F= '$1 == "PID" {print substr($0, 5); exit}' "$_serve_file")
  SERVE_PORT=$(awk -F= '$1 == "PORT" {print substr($0, 6); exit}' "$_serve_file")
  SERVE_URL=$(awk -F= '$1 == "URL" {print substr($0, 5); exit}' "$_serve_file")
  case $SERVE_PID in '' | *[!0-9]*) return 1 ;; esac
  case $SERVE_PORT in '' | *[!0-9]*) return 1 ;; esac
  [ "$SERVE_PID" -gt 1 ] 2>/dev/null && [ "$SERVE_PORT" -gt 0 ] 2>/dev/null && [ "$SERVE_PORT" -le 65535 ] 2>/dev/null && [ -n "$SERVE_URL" ]
}

serve_running() {
  _serve_file=$(serve_registry "$1")
  [ -f "$_serve_file" ] || return 1
  if serve_read "$1" && kill -0 "$SERVE_PID" 2>/dev/null && port_busy "$SERVE_PORT"; then
    return 0
  fi
  rm -f "$_serve_file"
  return 1
}

serve_pick_port() {
  _pick_original=$1
  _pick_explicit=$2
  case $_pick_original in '' | *[!0-9]*)
    printf '%s\n' 'PORT must be an integer from 1 through 65535' >&2
    return 1
    ;;
  esac
  _pick_port=$(printf '%d' "$_pick_original" 2>/dev/null) || {
    printf '%s\n' 'PORT must be an integer from 1 through 65535' >&2
    return 1
  }
  [ "$_pick_port" -ge 1 ] && [ "$_pick_port" -le 65535 ] || {
    printf '%s\n' 'PORT must be an integer from 1 through 65535' >&2
    return 1
  }
  _pick_start=$_pick_port
  if [ -n "$_pick_explicit" ]; then
    if port_busy "$_pick_port"; then
      printf 'port %s busy (%s); unset PORT or choose another port\n' "$_pick_port" "$(port_holder "$_pick_port")" >&2
      return 1
    fi
  else
    _pick_limit=$((_pick_start + 20))
    [ "$_pick_limit" -le 65535 ] || _pick_limit=65535
    while port_busy "$_pick_port"; do
      if [ "$_pick_port" -ge "$_pick_limit" ]; then
        printf 'no free port between %s and %s\n' "$_pick_start" "$_pick_limit" >&2
        return 1
      fi
      _pick_holder=$(port_holder "$_pick_port")
      _pick_next=$((_pick_port + 1))
      printf 'port %s busy (%s), using %s\n' "$_pick_port" "$_pick_holder" "$_pick_next" >&2
      _pick_port=$_pick_next
    done
  fi
  printf '%s\n' "$_pick_port"
}

serve_cleanup() {
  if serve_read "$_run_name" && [ "$SERVE_PID" = "$$" ]; then
    rm -f "$_run_file"
  fi
}

serve_signal() {
  trap '' INT TERM
  if [ -n "${_run_child:-}" ]; then
    kill -TERM "$_run_child" 2>/dev/null || :
    wait "$_run_child" 2>/dev/null || :
  fi
  exit "$1"
}

serve_run() {
  _run_name=$1
  _run_port=$2
  _run_url=$3
  shift 3
  [ "${1:-}" = -- ] || return 1
  shift
  _run_file=$(serve_registry "$_run_name")
  mkdir -p "${_run_file%/*}" || return 1
  umask 077
  printf 'PID=%s\nPORT=%s\nURL=%s\nSTARTED=%s\n' "$$" "$_run_port" "$_run_url" "$(date -u '+%Y-%m-%dT%H:%M:%SZ')" >"$_run_file" || return 1
  trap 'serve_cleanup' EXIT
  trap 'serve_signal 130' INT
  trap 'serve_signal 143' TERM
  printf '\nServing at %s\n\n' "$_run_url"
  "$@" &
  _run_child=$!
  _run_status=0
  wait "$_run_child" || _run_status=$?
  return "$_run_status"
}

serve_stop() {
  if ! serve_read "$1"; then
    rm -f "$(serve_registry "$1")"
    printf '%s is not running\n' "$1"
    return 0
  fi
  _stop_pid=$SERVE_PID
  if kill -0 "$_stop_pid" 2>/dev/null; then
    kill -TERM "$_stop_pid" 2>/dev/null || :
    _stop_tries=0
    while kill -0 "$_stop_pid" 2>/dev/null && [ "$_stop_tries" -lt 5 ]; do
      sleep 1
      _stop_tries=$((_stop_tries + 1))
    done
    if kill -0 "$_stop_pid" 2>/dev/null; then
      kill -KILL "$_stop_pid" 2>/dev/null || :
    fi
  fi
  rm -f "$(serve_registry "$1")"
  printf 'stopped %s (pid %s)\n' "$1" "$_stop_pid"
}
