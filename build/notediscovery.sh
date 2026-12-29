#!/bin/sh
#DOC Run NoteDiscovery against the public vault.
# NOTEDISCOVERY_SRC must contain backend/, frontend/, themes/, and locales/.
#DOC Optionally set NOTEDISCOVERY_PYTHON (default python3) and MCP_ENABLED (default false).
set -eu

fail() {
  printf 'notediscovery: %s\n' "$*" >&2
  exit 1
}

if [ -z "${PRJ_ROOT:-}" ]; then
  PRJ_ROOT=$(git rev-parse --show-toplevel 2>/dev/null) || fail 'run from a Git checkout or set PRJ_ROOT'
fi
: "${PRJ_ROOT:?PRJ_ROOT must point to the project repository root, or run from a Git checkout}"
repo_root=$(CDPATH='' cd "${PRJ_ROOT}" && pwd -P) || fail "cannot resolve PRJ_ROOT"
: "${PRJ_SCRIPTS:=${PRJ_BUILDIR:-${repo_root}/build}}"
PRJ_SCRIPTS=$(CDPATH='' cd "${PRJ_SCRIPTS}" && pwd -P) || fail 'cannot resolve PRJ_SCRIPTS'
export PRJ_SCRIPTS
# Server lifecycle lives in the Rust `serve` xtask binary; SERVE_BIN may
# point at a prebuilt binary (used by the test suites).
serve_cmd() {
  if [ -n "${SERVE_BIN:-}" ]; then
    "${SERVE_BIN}" "$@"
  else
    cargo run -q --locked --manifest-path "${repo_root}/Cargo.toml" -p xtask --bin serve -- "$@"
  fi
}
case ${1:-} in
--help)
  printf 'Usage: notediscovery.sh [--restart | --stop | --help]\n'
  exit 0
  ;;
--stop)
  serve_cmd stop notediscovery
  exit 0
  ;;
--restart) restart=1 ;;
'') ;;
*) fail 'usage: notediscovery.sh [--restart | --stop | --help]' ;;
esac
[ "$#" -le 1 ] || fail 'too many arguments'
selected_root=$(PRJ_ROOT="${repo_root}" "${PRJ_SCRIPTS}/toolchain.sh" vault-root "${repo_root}") || fail 'cannot select vault'
vault_root=$(CDPATH='' cd "${selected_root}" 2>/dev/null && pwd -P) || fail 'vault directory does not exist'
expected_notes_dir="${vault_root}/public"
notes_dir=$(CDPATH='' cd "${expected_notes_dir}" 2>/dev/null && pwd -P) || fail "public notes directory does not exist: ${expected_notes_dir}"
case "${notes_dir}" in
"${expected_notes_dir}") ;;
*) fail "notes directory must resolve exactly to ${expected_notes_dir} (got ${notes_dir})" ;;
esac

SERVE_URL=''
SERVE_PID=''
SERVE_GROUP=''
# This predicate intentionally returns failure when no managed server is running.
# shellcheck disable=SC2310
if serve_running_assignments=$(serve_cmd running notediscovery); then
  eval "${serve_running_assignments}"
  [ -r "/proc/${SERVE_GROUP}/environ" ] || fail 'cannot verify running notes service vault; stop it first'
  running_notes=$(tr '\000' '\n' <"/proc/${SERVE_GROUP}/environ" | awk 'index($0, "NOTES_DIR=") == 1 { print substr($0, 11); exit }')
  [ "${running_notes}" = "${notes_dir}" ] || fail 'running notes service uses a different vault; stop it first'
  if [ "${restart:-0}" = 1 ]; then
    serve_cmd stop notediscovery
  else
    printf 'already running: %s (pid %s)\n' "${SERVE_URL}" "${SERVE_PID}"
    exit 0
  fi
fi

: "${NOTEDISCOVERY_SRC:?NOTEDISCOVERY_SRC must point to the NoteDiscovery source directory (containing backend/, frontend/, themes/, locales/)}"
notediscovery_src=$(CDPATH='' cd "${NOTEDISCOVERY_SRC}" && pwd -P) || fail "cannot resolve NOTEDISCOVERY_SRC"
for d in backend frontend themes locales; do
  [ -d "${notediscovery_src}/${d}" ] || fail "NOTEDISCOVERY_SRC missing ${d}/ directory"
done

: "${NOTEDISCOVERY_PYTHON:=python3}"
command -v "${NOTEDISCOVERY_PYTHON}" >/dev/null 2>&1 || fail "NOTEDISCOVERY_PYTHON (${NOTEDISCOVERY_PYTHON}) not found in PATH"

umask 077
state_dir="${APP_STATE_DIR:-${HOME}/.local/state/source-of-truth/notediscovery}" # must match workspace.metadata.notes.state_dir (sunset script, D8)
mkdir -p -- "${state_dir}"
state_dir=$(CDPATH='' cd "${state_dir}" && pwd -P) || fail "cannot resolve APP_STATE_DIR"
case "${state_dir}/" in
"${repo_root}/"*) fail "APP_STATE_DIR must be outside the repository" ;;
"${vault_root}/"*) fail "APP_STATE_DIR must be outside the vault" ;;
*) ;;
esac
chmod 700 "${state_dir}"

plugins_dir="${state_dir}/plugins"
mkdir -p -- "${plugins_dir}"
plugins_dir=$(CDPATH='' cd "${plugins_dir}" && pwd -P) || fail "cannot resolve plugins directory"
case "${plugins_dir}/" in
"${repo_root}/"*) fail "plugins directory must be outside the repository" ;;
"${vault_root}/"*) fail "plugins directory must be outside the vault" ;;
*) ;;
esac
chmod 700 "${plugins_dir}"

environment_file="${state_dir}/notediscovery.env"
[ ! -L "${environment_file}" ] || fail "refusing symlinked environment file: ${environment_file}"
if [ -f "${environment_file}" ]; then
  chmod 600 "${environment_file}"
  set -a
  # shellcheck disable=SC1090
  . "${environment_file}"
  set +a
fi

bind_host="${HOST:-127.0.0.1}"
case "${bind_host}" in
*[!A-Za-z0-9._:-]*) fail "HOST contains unsupported characters" ;;
*) ;;
esac

port_number=$(serve_cmd pick-port "${PORT:-8000}" "${PORT:-}")
PORT=${port_number}
export PORT

bind_host_lower=$(printf '%s' "${bind_host}" | tr '[:upper:]' '[:lower:]')
case "${bind_host_lower}" in
127.0.0.1 | localhost | ::1) local_bind=true ;;
*) local_bind=false ;;
esac

auth_request="${AUTHENTICATION_ENABLED:-false}"
auth_request_lower=$(printf '%s' "${auth_request}" | tr '[:upper:]' '[:lower:]')
case "${auth_request_lower}" in
1 | true | yes) auth_enabled=true ;;
*) auth_enabled=false ;;
esac
if [ "${local_bind}" = false ]; then
  auth_enabled=true
fi
if [ "${auth_enabled}" = true ] && [ -z "${AUTHENTICATION_PASSWORD:-}" ]; then
  fail "set AUTHENTICATION_PASSWORD in ${environment_file} or the environment before enabling authentication"
fi

if [ -z "${AUTHENTICATION_SECRET_KEY:-}" ]; then
  # Generate 32 bytes (64 hex chars) from /dev/urandom
  AUTHENTICATION_SECRET_KEY=$(od -An -N32 -tx1 /dev/urandom | tr -d ' \n')
  printf '\nAUTHENTICATION_SECRET_KEY=%s\n' "${AUTHENTICATION_SECRET_KEY}" >>"${environment_file}"
  chmod 600 "${environment_file}"
fi

# MCP_ENABLED passthrough (default off)
mcp_enabled="${MCP_ENABLED:-false}"
mcp_enabled_lower=$(printf '%s' "${mcp_enabled}" | tr '[:upper:]' '[:lower:]')
case "${mcp_enabled_lower}" in
1 | true | yes) mcp_enabled=true ;;
*) mcp_enabled=false ;;
esac

config_file="${state_dir}/config.yaml"
[ ! -L "${config_file}" ] || fail "refusing symlinked config file: ${config_file}"

# Determine allowed_origins: restrict to actual bind origin instead of "*"
# For loopback binds, use http://<host>:<port>. For non-loopback, use the bind host.
if [ "${local_bind}" = true ]; then
  case "${bind_host}" in
  127.0.0.1 | localhost) allowed_origin="http://${bind_host}:${port_number}" ;;
  ::1) allowed_origin="http://[${bind_host}]:${port_number}" ;;
  *) allowed_origin="http://${bind_host}:${port_number}" ;;
  esac
else
  # Non-loopback: if HOST is 0.0.0.0 or ::, we can't know the public origin.
  # Use the bind host as-is; user should set SHARE_PUBLIC_ORIGIN for share links.
  allowed_origin="http://${bind_host}:${port_number}"
fi

# Generate config.yaml from shell (heredoc)
cat >"${config_file}" <<YAML
app:
  name: "NoteDiscovery"
server:
  host: "${bind_host}"
  port: ${port_number}
  reload: false
  allowed_origins: ["${allowed_origin}"]
  debug: false
  share_public_origin: ""
storage:
  notes_dir: "${notes_dir}"
  plugins_dir: "${plugins_dir}"
search:
  enabled: true
ui:
  default_theme: "light"
  autosave_delay_ms: 1000
authentication:
  enabled: ${auth_enabled}
  password: ""
  secret_key: "${AUTHENTICATION_SECRET_KEY}"
  session_max_age: 604800
  api_key: ""
mcp:
  enabled: ${mcp_enabled}
YAML
chmod 600 "${config_file}"

export PRJ_ROOT="${repo_root}"
export APP_STATE_DIR="${state_dir}"
export NOTEDISCOVERY_CONFIG="${config_file}"
export NOTES_DIR="${notes_dir}"
export PLUGINS_DIR="${plugins_dir}"
export AUTHENTICATION_ENABLED="${auth_enabled}"
export MCP_ENABLED="${mcp_enabled}"
# PYTHONPATH points to the installed package's site-packages in Nix, but when
# running outside Nix against a checkout + uv venv, the package is installed
# in the venv. We don't set PYTHONPATH here; the venv's python handles it.
# The runner sets it in flake.nix for the Nix case.

cd "${notediscovery_src}"
case "${bind_host}" in
*:*) serve_host="[${bind_host}]" ;;
*) serve_host=${bind_host} ;;
esac
serve_cmd run notediscovery "${port_number}" "http://${serve_host}:${port_number}/" -- \
  "${NOTEDISCOVERY_PYTHON}" -m uvicorn backend.main:app \
  --host "${bind_host}" \
  --port "${port_number}" \
  --timeout-graceful-shutdown 2
