#!/bin/sh
set -eu

source_root=$(CDPATH='' cd "$(dirname "$0")/.." && pwd -P)
test_base=$(mktemp -d)
trap 'rm -rf "${test_base}"' EXIT HUP INT TERM
test_repo=${test_base}/checkout\ %h\ with\ spaces
test_home=${test_base}/home
test_bin=${test_base}/bin
test_state=${test_base}/systemd-enabled
test_actions=${test_base}/systemd-actions
test_cargo_args=${test_base}/cargo-args
original_path=${PATH}
mkdir -p "${test_repo}/build" "${test_home}" "${test_bin}"
cp "${source_root}/build/web-service.sh" "${test_repo}/build/web-service.sh"
cp "${source_root}/build/web.sh" "${test_repo}/build/web.sh"
cp "${source_root}/build/toolchain.sh" "${test_repo}/build/toolchain.sh"
chmod 755 "${test_home}"

cat >"${test_bin}/nix" <<'MOCK_NIX'
#!/bin/sh
exit 0
MOCK_NIX

cat >"${test_bin}/cargo" <<'MOCK_CARGO'
#!/bin/sh
case " $* " in
  *' --bin toolchain '*) printf '%s\n' "${PRJ_ROOT}/content"; exit 0 ;;
esac
printf '%s\n' "$*" >"${TEST_CARGO_ARGS}"
MOCK_CARGO

cat >"${test_bin}/systemctl" <<'MOCK_SYSTEMCTL'
#!/bin/sh
if [ "${1:-}" != --user ]; then
  printf 'unexpected systemctl call: %s\n' "$*" >&2
  exit 2
fi
shift
case ${1:-} in
  show-environment) exit 0 ;;
  daemon-reload) printf '%s\n' daemon-reload >>"${TEST_ACTIONS}" ;;
  is-enabled)
    if [ -f "${TEST_STATE}" ]; then printf '%s\n' enabled; exit 0; fi
    printf '%s\n' disabled
    exit 1
    ;;
  enable) printf '%s\n' enable >>"${TEST_ACTIONS}"; : >"${TEST_STATE}" ;;
  disable) printf '%s\n' disable >>"${TEST_ACTIONS}"; rm -f "${TEST_STATE}" ;;
  show) printf '%s\n' inactive ;;
  *) printf 'unexpected systemctl call: %s\n' "$*" >&2; exit 2 ;;
esac
MOCK_SYSTEMCTL
chmod 755 "${test_bin}/nix" "${test_bin}/cargo" "${test_bin}/systemctl"

export HOME="${test_home}"
export XDG_CONFIG_HOME="${test_home}"/.config
export PATH="${test_bin}:${original_path}"
export TEST_ACTIONS="${test_actions}"
export TEST_STATE="${test_state}"
export TEST_CARGO_ARGS="${test_cargo_args}"
export PRJ_ROOT="${test_repo}"

"${test_repo}/build/web.sh" --headless
cargo_args=$(cat "${test_cargo_args}")
[ "${cargo_args}" = 'run --locked -- --open --headless' ] || {
  printf '%s\n' '.web --headless did not start in browser-free mode' >&2
  exit 1
}

status_before=$("${test_repo}/build/web.sh" --service status --json)
case ${status_before} in
*'"supported":true'*'"installed":false'*'"enabled":false'*'"active":false'*) ;;
*)
  printf 'unexpected initial service status: %s\n' "${status_before}" >&2
  exit 1
  ;;
esac

enable_output=$("${test_repo}/build/web-service.sh" enable)
case ${enable_output} in
*'next desktop sign-in'*) ;;
*)
  printf 'enable did not describe next sign-in: %s\n' "${enable_output}" >&2
  exit 1
  ;;
esac
status_enabled=$("${test_repo}/build/web-service.sh" status --json)
case ${status_enabled} in
*'"installed":true'*'"enabled":true'*'"active":false'*) ;;
*)
  printf 'unexpected enabled service status: %s\n' "${status_enabled}" >&2
  exit 1
  ;;
esac
unit=$(printf '%s\n' "${status_enabled}" | sed -n 's/.*"unit":"\([^"]*\)".*/\1/p')
[ -n "${unit}" ] || {
  printf '%s\n' 'status JSON did not include its unit name' >&2
  exit 1
}
unit_file=${XDG_CONFIG_HOME}/systemd/user/${unit}
[ -f "${unit_file}" ] || {
  printf '%s\n' 'enable did not create the user unit' >&2
  exit 1
}
if command -v systemd-analyze >/dev/null 2>&1; then
  # The offline verifier creates a test manager that requires a runtime directory.
  test_runtime=${test_base}/runtime
  mkdir -m 700 "${test_runtime}"
  XDG_RUNTIME_DIR="${test_runtime}" systemd-analyze --user verify "${unit_file}"
else
  printf '%s\n' 'web-service: systemd-analyze unavailable. Skipping user unit verification.'
fi
rg -q '^PartOf=graphical-session.target$' "${unit_file}"
rg -q '^WantedBy=graphical-session.target$' "${unit_file}"
rg -q '^ExecStart="[^"]*/nix" "develop" "--no-write-lock-file" "[^"]*checkout %%h with spaces" "--command" "[^"]*/build/web\.sh" --headless$' "${unit_file}"
rg -Fq 'checkout %%h with spaces' "${unit_file}"
if rg -qi '"--open"|browser|""$' "${unit_file}"; then
  printf '%s\n' 'the service unit must not open a browser or append an empty argument' >&2
  exit 1
fi
home_mode=$(stat -c '%a' "${test_home}")
[ "${home_mode}" = 755 ] || {
  printf '%s\n' 'service setup changed the existing config directory mode' >&2
  exit 1
}

disable_output=$("${test_repo}/build/web-service.sh" disable)
case ${disable_output} in
*'current app keeps running'*) ;;
*)
  printf 'disable did not preserve the current app: %s\n' "${disable_output}" >&2
  exit 1
  ;;
esac
status_disabled=$("${test_repo}/build/web-service.sh" status --json)
case ${status_disabled} in
*'"installed":true'*'"enabled":false'*'"active":false'*) ;;
*)
  printf 'unexpected disabled service status: %s\n' "${status_disabled}" >&2
  exit 1
  ;;
esac
if rg -q 'start|stop|--now|restart' "${test_actions}"; then
  printf '%s\n' 'the helper must not start, stop, or restart the current app' >&2
  exit 1
fi

printf '%s\n' '# Managed by Source of Truth: /another/checkout' >"${unit_file}"
if "${test_repo}/build/web-service.sh" enable >/dev/null 2>&1; then
  printf '%s\n' 'the helper replaced a conflicting unit file' >&2
  exit 1
fi
foreign_owner=$(head -n 1 "${unit_file}")
[ "${foreign_owner}" = '# Managed by Source of Truth: /another/checkout' ] || {
  printf '%s\n' 'the helper modified the conflicting unit file' >&2
  exit 1
}

linked_config=${test_base}/linked-config
linked_target=${test_base}/linked-unit-target
mkdir -p "${linked_config}/systemd" "${linked_target}"
ln -s "${linked_target}" "${linked_config}/systemd/user"
XDG_CONFIG_HOME=${linked_config}
export XDG_CONFIG_HOME
if "${test_repo}/build/web-service.sh" enable >/dev/null 2>&1; then
  printf '%s\n' 'the helper followed a symlinked user unit directory' >&2
  exit 1
fi
linked_files=$(rg --files "${linked_target}" || :)
[ -z "${linked_files}" ] || {
  printf '%s\n' 'the helper wrote through the symlinked user unit directory' >&2
  exit 1
}

printf '%s\n' 'web-service: passed'
