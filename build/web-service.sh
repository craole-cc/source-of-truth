#!/bin/sh
#DOC Manage optional desktop sign-in startup for the private web app.
# shellcheck disable=SC2310,SC2312
# Service state probes intentionally run as command substitutions or conditions.
set -eu

fail() {
  printf 'web service: %s\n' "$*" >&2
  exit 1
}

resolve_root() {
  if [ -n "${PRJ_ROOT:-}" ]; then
    CDPATH='' cd "${PRJ_ROOT}" && pwd -P
  else
    _script_dir=$(CDPATH='' cd "$(dirname "$0")" && pwd -P) || return 1
    CDPATH='' cd "${_script_dir}/.." && pwd -P
  fi
}

root=$(resolve_root) || fail 'cannot resolve the repository checkout'
config_home=${XDG_CONFIG_HOME:-${HOME:?HOME is not set}/.config}
unit_dir=${config_home}/systemd/user
checksum=$(printf '%s' "${root}" | sha256sum) || fail 'cannot hash the repository path'
checksum=${checksum%% *}
unit="sot-vault-search-${checksum}.service"
unit_file=${unit_dir}/${unit}

json_escape() {
  printf '%s' "$1" | sed 's/\\/\\\\/g; s/"/\\"/g'
}

unit_quote() {
  _quoted=$(printf '%s' "$1" | sed 's/\\/\\\\/g; s/"/\\"/g; s/%/%%/g')
  printf '"%s"' "${_quoted}"
}

unit_path() {
  printf '%s' "$1" | sed 's/\\/\\x5c/g; s/ /\\x20/g; s/"/\\x22/g; s/%/%%/g'
}

manager_available() {
  command -v systemctl >/dev/null 2>&1 || return 1
  systemctl --user show-environment >/dev/null 2>&1
}

status() {
  _json=${1:-0}
  _installed=false
  _enabled=false
  _active=false
  _supported=false
  if manager_available; then
    _supported=true
    [ ! -f "${unit_file}" ] || _installed=true
    if systemctl --user is-enabled "${unit}" >/dev/null 2>&1; then
      _enabled=true
    fi
    _active_state=$(systemctl --user show "${unit}" --property=ActiveState --value 2>/dev/null || :)
    [ "${_active_state}" != active ] || _active=true
  fi
  if [ "${_json}" = 1 ]; then
    _json_unit=$(json_escape "${unit}")
    printf '{"supported":%s,"installed":%s,"enabled":%s,"active":%s,"unit":"%s"}\n' \
      "${_supported}" "${_installed}" "${_enabled}" "${_active}" "${_json_unit}"
  else
    if _vault=$("${root}/build/toolchain.sh" vault-root "${root}"); then
      printf 'Configured vault: %s\n' "${_vault}"
      printf '%s\n' 'A running app may use an earlier selection until restarted.'
    else
      printf '%s\n' 'Configured vault: unavailable' >&2
    fi
    if [ "${_supported}" = false ]; then
      printf '%s\n' 'User systemd manager is unavailable.'
    else
      printf 'Desktop sign-in startup: %s\n' "$([ "${_enabled}" = true ] && printf enabled || printf disabled)"
      printf 'Service file: %s\n' "$([ "${_installed}" = true ] && printf installed || printf missing)"
      printf 'Service process: %s\n' "$([ "${_active}" = true ] && printf active || printf inactive)"
      printf 'Unit: %s\n' "${unit}"
    fi
  fi
}

write_unit() {
  _tailnet=${1:-false}
  _nix=$(command -v nix 2>/dev/null || :)
  case ${_nix} in
  /*) ;;
  *) fail 'Nix must be available in PATH before enabling desktop startup' ;;
  esac
  _systemctl=$(command -v systemctl 2>/dev/null || :)
  case ${_systemctl} in
  /*) ;;
  *) fail 'systemctl is unavailable' ;;
  esac

  [ ! -L "${config_home}/systemd" ] || fail "refusing symlinked systemd configuration directory: ${config_home}/systemd"
  [ ! -L "${unit_dir}" ] || fail "refusing symlinked user unit directory: ${unit_dir}"
  mkdir -p "${unit_dir}" || fail "cannot create ${unit_dir}"
  if [ -e "${unit_file}" ] || [ -L "${unit_file}" ]; then
    [ ! -L "${unit_file}" ] || fail "refusing symlinked unit file: ${unit_file}"
    if ! awk -v root="${root}" 'NR == 1 && $0 == "# Managed by Source of Truth: " root {found=1} END {exit !found}' "${unit_file}"; then
      fail "refusing to replace an unmanaged unit file: ${unit_file}"
    fi
  fi

  _temporary=${unit_file}.$$.tmp
  trap 'rm -f "${_temporary}"' EXIT HUP INT TERM
  {
    printf '# Managed by Source of Truth: %s\n' "${root}"
    printf '%s\n' '[Unit]'
    printf '%s\n' 'Description=Source of Truth private Vault Search'
    printf '%s\n' 'After=graphical-session.target'
    printf '%s\n' 'PartOf=graphical-session.target'
    printf '\n%s\n' '[Service]'
    printf '%s\n' 'Type=simple'
    printf 'WorkingDirectory=%s\n' "$(unit_path "${root}")"
    printf 'Environment=PRJ_ROOT=%s\n' "$(unit_quote "${root}")"
    printf 'Environment=PRJ_SCRIPTS=%s\n' "$(unit_quote "${root}/build")"
    printf 'ExecStart=%s %s %s %s %s %s --headless%s\n' \
      "$(unit_quote "${_nix}")" \
      "$(unit_quote develop)" \
      "$(unit_quote --no-write-lock-file)" \
      "$(unit_quote "${root}")" \
      "$(unit_quote --command)" \
      "$(unit_quote "${root}/build/web.sh")" \
      "$([ "${_tailnet}" != true ] || printf ' --tailscale')"
    printf '%s\n' 'Restart=on-failure' 'RestartSec=5s' 'TimeoutStopSec=20s'
    printf '\n%s\n' '[Install]'
    printf '%s\n' 'WantedBy=graphical-session.target'
  } >"${_temporary}" || fail 'could not write the unit file'
  chmod 644 "${_temporary}" || fail 'could not set unit permissions'
  mv -f "${_temporary}" "${unit_file}" || fail 'could not install the unit file'
  trap - EXIT HUP INT TERM
}

case ${1:-status} in
--help | -h)
  printf '%s\n' \
    'Usage: .serve --service [enable [--tailscale] | disable | status [--json]]' \
    'Enable quiet startup at desktop sign-in, disable it, or show its status.' \
    '--tailscale publishes the public app on the tailnet using its bound port.'
  ;;
status)
  [ "$#" -le 2 ] || fail 'usage: status [--json]'
  case ${2:-} in '') status ;; --json) status 1 ;; *) fail 'usage: status [--json]' ;; esac
  ;;
enable)
  _tailnet=false
  case ${2:-} in
  '') ;;
  --tailscale) _tailnet=true ;;
  *) fail 'usage: enable [--tailscale]' ;;
  esac
  [ "$#" -le 2 ] || fail 'usage: enable [--tailscale]'
  manager_available || fail 'the per-user systemd manager is unavailable'
  write_unit "${_tailnet}"
  systemctl --user daemon-reload || fail 'systemd could not reload user units'
  systemctl --user enable "${unit}" || fail 'systemd could not enable desktop startup'
  if [ "${_tailnet}" = true ]; then
    printf 'Enabled desktop sign-in startup with tailnet publishing (%s).\n' "${unit}"
  else
    printf 'Enabled quiet desktop sign-in startup (%s). It starts at the next desktop sign-in.\n' "${unit}"
  fi
  ;;
disable)
  [ "$#" -eq 1 ] || fail 'usage: disable'
  manager_available || fail 'the per-user systemd manager is unavailable'
  if systemctl --user is-enabled "${unit}" >/dev/null 2>&1; then
    systemctl --user disable "${unit}" || fail 'systemd could not disable desktop startup'
  fi
  printf 'Disabled future desktop sign-in startup (%s). The current app keeps running.\n' "${unit}"
  ;;
*)
  fail 'usage: .serve --service [enable | disable | status [--json]]'
  ;;
esac
