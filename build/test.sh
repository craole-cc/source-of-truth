#!/bin/sh
#DOC Run the shell regression suites
set -u
: "${PRJ_ROOT:?PRJ_ROOT is not set; source build/env.sh first}"
: "${PRJ_SCRIPTS:=${PRJ_BUILDIR:-${PRJ_ROOT}/build}}"
export PRJ_SCRIPTS
test_mode=--shell
test_watch=false
for option in "$@"; do
  case ${option} in
  --shell | --rust | --all) test_mode=${option} ;;
  -w | --watch) test_watch=true ;;
  -h | --help)
    printf '%s\n' 'Usage: .test [--shell | --rust | --all] [--watch]' 'Shell regression suites are the default.'
    exit 0
    ;;
  *)
    printf 'test: unknown option %s\n' "${option}" >&2
    exit 2
    ;;
  esac
done
cd "${PRJ_ROOT}" || exit 1
if [ "${test_watch}" = true ]; then
  command -v watchexec >/dev/null 2>&1 || {
    printf '%s\n' 'test: watchexec is required' >&2
    exit 1
  }
  exec watchexec --restart --shell=none --debounce 300ms --exts rs,toml,lock,css,sh,py \
    --watch tests --watch "${PRJ_SCRIPTS}" --watch controller --watch interfaces --watch configuration --watch macros \
    --watch Cargo.toml --watch Cargo.lock \
    -- "${PRJ_SCRIPTS}/test.sh" "${test_mode}"
fi
if [ "${test_mode}" = --rust ]; then
  exec cargo test --workspace --locked
fi
TMPDIR=${APP_TEST_TMPDIR:-/var/tmp}
export TMPDIR
test_tmp=$(mktemp -d) || exit 1
trap 'rm -rf "$test_tmp"' EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM
if ! fd -t f -e sh . "${PRJ_ROOT}/tests" >"${test_tmp}/suites"; then
  printf '%s\n' 'test: could not discover regression suites' >&2
  exit 1
fi
sort "${test_tmp}/suites" -o "${test_tmp}/suites"
status=0
while IFS= read -r suite; do
  name=${suite#"${PRJ_ROOT}"/}
  printf '%s: running\n' "${name}"
  if sh "${suite}" >"${test_tmp}/output" 2>&1; then
    printf '%s: passed\n' "${name}"
  else
    printf '%s: FAILED\n' "${name}"
    cat "${test_tmp}/output" >&2
    status=1
  fi
done <"${test_tmp}/suites"
if [ "${test_mode}" = --all ]; then
  cargo test --workspace --locked || status=1
fi
exit "${status}"
