#!/bin/sh
# Shared foreground server lifecycle helpers.
: "${PRJ_SCRIPTS:=${PRJ_BUILDIR:-${PRJ_ROOT:?}/.build}}"
export PRJ_SCRIPTS

# The long-lived group leader remains identifiable if the launcher is killed.
if [ "${1:-}" = --serve-group ]; then
  shift
  "$@" &
  wait "$!"
  exit $?
fi

port_busy() {
  if command -v ss >/dev/null 2>&1; then
    if _port_listeners=$(ss -ltnH "sport = :$1" 2>/dev/null); then
      [ -n "${_port_listeners}" ]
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

# Read command lines without interpreting registry contents as shell code.
serve_command() {
  if [ -r "/proc/$1/cmdline" ]; then
    tr '\000' ' ' <"/proc/$1/cmdline" | awk '{sub(/ +$/, ""); print}'
  else
    ps -o args= -p "$1" 2>/dev/null | awk '{sub(/^ +/, ""); sub(/ +$/, ""); print}'
  fi
}

# The start time distinguishes recycled PIDs, even when the command is identical.
serve_identity() {
  if [ -r "/proc/$1/stat" ]; then
    awk '{sub(/^.*\) /, ""); print $20}' "/proc/$1/stat"
  else
    ps -o lstart= -p "$1" 2>/dev/null | awk '{sub(/^ +/, ""); print}'
  fi
}

serve_read() {
  _serve_file=$(serve_registry "$1")
  [ -f "${_serve_file}" ] || return 1
  SERVE_PID=$(awk -F= '$1 == "PID" {print substr($0, 5); exit}' "${_serve_file}")
  SERVE_PORT=$(awk -F= '$1 == "PORT" {print substr($0, 6); exit}' "${_serve_file}")
  SERVE_URL=$(awk -F= '$1 == "URL" {print substr($0, 5); exit}' "${_serve_file}")
  SERVE_COMMAND=$(awk -F= '$1 == "COMMAND" {print substr($0, 9); exit}' "${_serve_file}")
  SERVE_IDENTITY=$(awk -F= '$1 == "IDENTITY" {print substr($0, 10); exit}' "${_serve_file}")
  SERVE_GROUP=$(awk -F= '$1 == "PGID" {print substr($0, 6); exit}' "${_serve_file}")
  SERVE_GROUP_COMMAND=$(awk -F= '$1 == "GROUP_COMMAND" {print substr($0, 15); exit}' "${_serve_file}")
  SERVE_GROUP_IDENTITY=$(awk -F= '$1 == "GROUP_IDENTITY" {print substr($0, 16); exit}' "${_serve_file}")
  case ${SERVE_PID} in '' | *[!0-9]*) return 1 ;; *) ;; esac
  case ${SERVE_PORT} in '' | *[!0-9]*) return 1 ;; *) ;; esac
  case ${SERVE_GROUP} in '' | *[!0-9]*) return 1 ;; *) ;; esac
  [ "${SERVE_PID}" -gt 1 ] 2>/dev/null && [ "${SERVE_GROUP}" -gt 1 ] 2>/dev/null &&
    [ "${SERVE_PORT}" -gt 0 ] 2>/dev/null && [ "${SERVE_PORT}" -le 65535 ] 2>/dev/null &&
    [ -n "${SERVE_URL}" ] && [ -n "${SERVE_COMMAND}" ] && [ -n "${SERVE_IDENTITY}" ] &&
    [ -n "${SERVE_GROUP_COMMAND}" ] && [ -n "${SERVE_GROUP_IDENTITY}" ]
}

serve_alive() {
  kill -0 "$1" 2>/dev/null || return 1
  if [ -r "/proc/$1/stat" ]; then
    _serve_state=$(awk '{sub(/^.*\) /, ""); print $1}' "/proc/$1/stat")
  else
    _serve_state=$(ps -o stat= -p "$1" 2>/dev/null | awk '{print $1}')
  fi
  case ${_serve_state} in '' | Z*) return 1 ;; *) ;; esac
  return 0
}

serve_matches() {
  serve_alive "$1" || return 1
  _serve_current_command=$(serve_command "$1") || return 1
  [ "${_serve_current_command}" = "$2" ] || return 1
  _serve_current_identity=$(serve_identity "$1") || return 1
  [ "${_serve_current_identity}" = "$3" ]
}

serve_group_matches() {
  serve_matches "${SERVE_GROUP}" "${SERVE_GROUP_COMMAND}" "${SERVE_GROUP_IDENTITY}" || return 1
  _serve_current_group=$(ps -o pgid= -p "${SERVE_GROUP}" 2>/dev/null | tr -d ' ') || return 1
  [ "${_serve_current_group}" = "${SERVE_GROUP}" ]
}

serve_running() {
  _serve_file=$(serve_registry "$1")
  [ -f "${_serve_file}" ] || return 1
  if serve_read "$1" && serve_group_matches && port_busy "${SERVE_PORT}"; then
    if serve_matches "${SERVE_PID}" "${SERVE_COMMAND}" "${SERVE_IDENTITY}"; then
      return 0
    fi
    # A dead launcher can leave its server alive; preserve the registry for stop.
    if ! serve_alive "${SERVE_PID}"; then
      SERVE_PID=${SERVE_GROUP}
      return 0
    fi
  fi
  rm -f "${_serve_file}"
  return 1
}

serve_pick_port() {
  _pick_original=$1
  _pick_explicit=$2
  case ${_pick_original} in '' | *[!0-9]*)
    printf '%s\n' 'PORT must be an integer from 1 through 65535' >&2
    return 1
    ;;
  *) ;;
  esac
  _pick_port=$(printf '%d' "${_pick_original}" 2>/dev/null) || {
    printf '%s\n' 'PORT must be an integer from 1 through 65535' >&2
    return 1
  }
  [ "${_pick_port}" -ge 1 ] && [ "${_pick_port}" -le 65535 ] || {
    printf '%s\n' 'PORT must be an integer from 1 through 65535' >&2
    return 1
  }
  _pick_start=${_pick_port}
  if [ -n "${_pick_explicit}" ]; then
    if port_busy "${_pick_port}"; then
      _pick_holder=$(port_holder "${_pick_port}") || return 1
      printf 'port %s busy (%s); unset PORT or choose another port\n' "${_pick_port}" "${_pick_holder}" >&2
      return 1
    fi
  else
    _pick_limit=$((_pick_start + 20))
    [ "${_pick_limit}" -le 65535 ] || _pick_limit=65535
    while port_busy "${_pick_port}"; do
      if [ "${_pick_port}" -ge "${_pick_limit}" ]; then
        printf 'no free port between %s and %s\n' "${_pick_start}" "${_pick_limit}" >&2
        return 1
      fi
      _pick_holder=$(port_holder "${_pick_port}")
      _pick_next=$((_pick_port + 1))
      printf 'port %s busy (%s), using %s\n' "${_pick_port}" "${_pick_holder}" "${_pick_next}" >&2
      _pick_port=${_pick_next}
    done
  fi
  printf '%s\n' "${_pick_port}"
}

serve_cleanup() {
  if serve_read "${_run_name}" && [ "${SERVE_PID}" = "$$" ]; then
    rm -f "${_run_file}"
  fi
  if command -v serve_cleanup_hook >/dev/null 2>&1; then
    serve_cleanup_hook
  fi
}

serve_signal() {
  trap '' INT TERM
  if [ -n "${_run_child:-}" ]; then
    kill -TERM -- "-${_run_child}" 2>/dev/null || :
    wait "${_run_child}" 2>/dev/null || :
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
  if ! command -v setsid >/dev/null 2>&1; then
    printf '%s\n' 'serve: setsid is required to manage server processes' >&2
    return 1
  fi
  _run_file=$(serve_registry "${_run_name}")
  mkdir -p "${_run_file%/*}" || return 1
  umask 077
  _run_command=$(serve_command "$$")
  _run_identity=$(serve_identity "$$")
  [ -n "${_run_command}" ] && [ -n "${_run_identity}" ] || {
    printf '%s\n' 'serve: cannot identify launcher process' >&2
    return 1
  }
  setsid sh "${PRJ_SCRIPTS}/serve.sh" --serve-group "$@" &
  _run_child=$!
  _run_tries=0
  while :; do
    _run_group=$(ps -o pgid= -p "${_run_child}" 2>/dev/null | tr -d ' ')
    _run_group_command=$(serve_command "${_run_child}")
    _run_group_identity=$(serve_identity "${_run_child}")
    case ${_run_group_command} in
    *"${PRJ_SCRIPTS}/serve.sh --serve-group "*) _run_group_ready=1 ;;
    *) _run_group_ready=0 ;;
    esac
    if [ "${_run_group}" = "${_run_child}" ] && [ "${_run_group_ready}" = 1 ] && [ -n "${_run_group_identity}" ]; then break; fi
    if ! kill -0 "${_run_child}" 2>/dev/null || [ "${_run_tries}" -ge 50 ]; then
      printf '%s\n' 'serve: cannot establish server process group' >&2
      kill "${_run_child}" 2>/dev/null || :
      wait "${_run_child}" 2>/dev/null || :
      return 1
    fi
    _run_tries=$((_run_tries + 1))
    sleep 0.1
  done
  _run_tmp="${_run_file}.$$.tmp"
  _run_started=$(date -u '+%Y-%m-%dT%H:%M:%SZ') || return 1
  if { printf 'PID=%s\nPORT=%s\nURL=%s\nSTARTED=%s\nCOMMAND=%s\nIDENTITY=%s\nPGID=%s\nGROUP_COMMAND=%s\nGROUP_IDENTITY=%s\n' \
    "$$" "${_run_port}" "${_run_url}" "${_run_started}" \
    "${_run_command}" "${_run_identity}" "${_run_child}" "${_run_group_command}" "${_run_group_identity}" >"${_run_tmp}" &&
    mv "${_run_tmp}" "${_run_file}"; }; then
    :
  else
    rm -f "${_run_tmp}"
    kill -TERM -- "-${_run_child}" 2>/dev/null || :
    wait "${_run_child}" 2>/dev/null || :
    return 1
  fi
  trap 'serve_cleanup' EXIT
  trap 'serve_signal 130' INT
  trap 'serve_signal 143' TERM
  printf '\nServing at %s\n\n' "${_run_url}"
  _run_status=0
  wait "${_run_child}" || _run_status=$?
  return "${_run_status}"
}

serve_stop() {
  _stop_file=$(serve_registry "$1")
  if ! serve_read "$1"; then
    rm -f "${_stop_file}"
    printf '%s is not running\n' "$1"
    return 0
  fi
  _stop_pid=${SERVE_PID}
  _stop_group=${SERVE_GROUP}
  if serve_alive "${_stop_pid}" && ! serve_matches "${_stop_pid}" "${SERVE_COMMAND}" "${SERVE_IDENTITY}"; then
    rm -f "${_stop_file}"
    printf '%s registry is stale; no process signalled\n' "$1"
    return 0
  fi
  if ! serve_group_matches; then
    rm -f "${_stop_file}"
    printf '%s registry is stale; no process signalled\n' "$1"
    return 0
  fi
  # Both the group leader and, when present, the launcher were verified.
  kill -TERM -- "-${_stop_group}" 2>/dev/null || :
  if serve_matches "${_stop_pid}" "${SERVE_COMMAND}" "${SERVE_IDENTITY}"; then
    kill -TERM "${_stop_pid}" 2>/dev/null || :
  fi
  _stop_tries=0
  while serve_group_matches && [ "${_stop_tries}" -lt 5 ]; do
    sleep 1
    _stop_tries=$((_stop_tries + 1))
  done
  if serve_group_matches; then
    kill -KILL -- "-${_stop_group}" 2>/dev/null || :
  fi
  rm -f "${_stop_file}"
  printf 'stopped %s (pid %s)\n' "$1" "${_stop_pid}"
}
