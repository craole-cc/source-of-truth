#!/bin/sh
#DOC Open the local app in a browser or stop the unified application.
set -eu
: "${PRJ_ROOT:?PRJ_ROOT is not set; load the project environment first}"
cd "${PRJ_ROOT}"
detach=0
headless=0
remaining=$#
while [ "${remaining}" -gt 0 ]; do
  argument=$1
  shift
  case ${argument} in
  --detach | --det*) detach=1 ;;
  --headless)
    headless=1
    set -- "$@" "${argument}"
    ;;
  *) set -- "$@" "${argument}" ;;
  esac
  remaining=$((remaining - 1))
done

case ${1:-} in
--service | --help | --stop) ;;
*)
  if vault_path=$("${PRJ_ROOT}/build/toolchain.sh" vault-root "${PRJ_ROOT}"); then
    printf 'Configured vault: %s\n' "${vault_path}"
    printf '%s\n' 'A running app may use an earlier selection until restarted.'
  else
    printf '%s\n' 'Could not resolve the configured vault; startup was not attempted.' >&2
    exit 1
  fi
  ;;
esac

if [ "${detach}" -eq 1 ]; then
  if [ "${headless}" -ne 1 ]; then
    printf '%s\n' 'Detached startup requires --headless.' >&2
    exit 2
  fi
  for argument; do
    case ${argument} in
    --headless | --tailscale | --restart) ;;
    *)
      printf 'Unsupported detached option: %s\n' "${argument}" >&2
      exit 2
      ;;
    esac
  done
  state_dir=${XDG_STATE_HOME:-"${HOME:?HOME is not set}/.local/state"}/sot
  (
    umask 077
    mkdir -p "${state_dir}"
  )
  log_file=$(
    umask 077
    mktemp "${state_dir}/serve.XXXXXXXX.log"
  )
  nohup setsid cargo run --locked -- --open "$@" </dev/null >"${log_file}" 2>&1 &
  child=$!
  printf 'Starting in the background. Log: %s\n' "${log_file}"
  attempts=0
  while [ "${attempts}" -lt 30 ]; do
    if grep -q '^Local Source of Truth (Vault Search): ' "${log_file}" &&
      grep -q '^Public Source of Truth (Notes): ' "${log_file}"; then
      printf '%s\n' 'App listeners started; vault indexing may still be in progress.'
      grep -E '^(Public Source of Truth \(Notes\): |Local Source of Truth \(Vault Search\): |Published tailnet port |Tailnet publishing skipped:)' "${log_file}" || :
      exit 0
    fi
    if ! kill -0 "${child}" 2>/dev/null; then
      if wait "${child}"; then
        printf '%s\n' 'Startup command exited; the app may already be running.'
        grep -E '^(Public Source of Truth \(Notes\): |Local Source of Truth \(Vault Search\): |Published tailnet port |Tailnet publishing skipped:)' "${log_file}" || :
        exit 0
      else
        printf 'Startup failed; check %s\n' "${log_file}" >&2
        exit 1
      fi
    fi
    sleep 1
    attempts=$((attempts + 1))
  done
  printf '%s\n' 'Startup is still in progress; check the log for status.'
  exit 0
fi
case ${1:-} in
--service)
  shift
  exec "${PRJ_ROOT}/build/web-service.sh" "$@"
  ;;
--help)
  printf '%s\n' 'Usage: .serve [--restart] [--browser | --headless [--tailscale] [--detach]] | --stop | --service [enable [--tailscale] | disable | status] | --help'
  exit 0
  ;;
--stop)
  [ "$#" -eq 1 ] || exit 2
  exec cargo run --locked -- "$1"
  ;;
'') exec cargo run --locked -- --open ;;
*)
  exec cargo run --locked -- --open "$@"
  ;;
esac
