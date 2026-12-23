#!/bin/sh
#DOC Run the regression suites (exports and pushes results by default)
set -u
test_mode=--shell
test_watch=false
test_export=true
for option in "$@"; do
  case ${option} in
  --shell | --rust | --all) test_mode=${option} ;;
  -w | --watch) test_watch=true ;;
  --export) test_export=true ;;
  --no-export) test_export=false ;;
  -h | --help)
    printf '%s\n' 'Usage: .test [--shell | --rust | --all] [--watch] [--export | --no-export]' \
      'Shell regression suites are the default. Results are exported to' \
      'test-results/ and pushed by default; --no-export skips that.'
    exit 0
    ;;
  *)
    printf 'test: unknown option %s\n' "${option}" >&2
    exit 2
    ;;
  esac
done
: "${PRJ_ROOT:?PRJ_ROOT is not set; source build/env.sh first}"
: "${PRJ_SCRIPTS:=${PRJ_BUILDIR:-${PRJ_ROOT}/build}}"
export PRJ_SCRIPTS
cd "${PRJ_ROOT}" || exit 1
if [ "${test_watch}" = true ]; then
  if [ "${test_export}" = true ]; then
    printf '%s\n' 'test: watch mode implies --no-export'
    test_export=false
  fi
  command -v watchexec >/dev/null 2>&1 || {
    printf '%s\n' 'test: watchexec is required' >&2
    exit 1
  }
  exec watchexec --restart --shell=none --debounce 300ms --exts rs,toml,lock,css,sh,py \
    --watch tests --watch "${PRJ_SCRIPTS}" --watch controller --watch interfaces --watch configuration --watch macros \
    --watch Cargo.toml --watch Cargo.lock \
    -- "${PRJ_SCRIPTS}/test.sh" "${test_mode}" --no-export
fi
TMPDIR=${APP_TEST_TMPDIR:-/var/tmp}
export TMPDIR
test_tmp=$(mktemp -d) || exit 1
trap 'rm -rf "$test_tmp"' EXIT
trap 'exit 129' HUP
trap 'exit 130' INT
trap 'exit 143' TERM
run_log="${test_tmp}/run.log"
status=0
: >"${test_tmp}/status"

# The run itself writes its status into $test_tmp/status because the pipeline
# below executes run_tests in a subshell.
run_tests() {
  if [ "${test_mode}" != --rust ]; then
    if ! fd -t f -e sh . "${PRJ_ROOT}/tests" >"${test_tmp}/suites"; then
      printf '%s\n' 'test: could not discover regression suites' >&2
      printf '%s\n' 1 >"${test_tmp}/status"
      return 0
    fi
    sort "${test_tmp}/suites" -o "${test_tmp}/suites"
    while IFS= read -r suite; do
      name=${suite#"${PRJ_ROOT}"/}
      printf '%s: running\n' "${name}"
      if sh "${suite}" >"${test_tmp}/output" 2>&1; then
        printf '%s: passed\n' "${name}"
      else
        printf '%s: FAILED\n' "${name}"
        cat "${test_tmp}/output" >&2
        printf '%s\n' 1 >"${test_tmp}/status"
      fi
    done <"${test_tmp}/suites"
  fi
  if [ "${test_mode}" = --rust ] || [ "${test_mode}" = --all ]; then
    cargo test --workspace --locked || printf '%s\n' 1 >"${test_tmp}/status"
  fi
  return 0
}

run_tests 2>&1 | tee "${run_log}"
if [ -s "${test_tmp}/status" ]; then
  status=$(cat "${test_tmp}/status")
fi

if [ "${test_export}" = true ]; then
  stamp=$(date -u +%Y%m%dT%H%M%SZ)
  results_dir="${PRJ_ROOT}/test-results"
  report="${results_dir}/${stamp}.md"
  mkdir -p "${results_dir}" || exit 1
  {
    printf '# Test results — %s\n\n' "${stamp}"
    printf '## Command\n\n'
    printf '`build/test.sh %s` on %s (head %s)\n\n' \
      "${test_mode}" "$(hostname)" "$(git rev-parse --short HEAD 2>/dev/null)"
    printf '## Summary (rc=%s)\n\n```\n' "${status}"
    grep -E ": passed$|: FAILED$|^test result:" "${run_log}" | sed -n '1,150p'
    printf '```\n'
    if [ "${status}" -ne 0 ]; then
      printf '\n## Failure output\n\n```\n'
      # Windows around each failure marker instead of "first FAILED to EOF":
      # later cargo warning floods must not push the real error past the cap.
      awk '
        { lines[NR] = $0 }
        /FAILED|fatal:|panicked at|error:/ { hit[NR] = 1 }
        END {
          for (n = 1; n <= NR; n++) if (n in hit)
            for (i = (n > 6 ? n - 6 : 1); i <= n + 30 && i <= NR; i++) show[i] = 1
          shown = 0
          for (n = 1; n <= NR; n++) if (n in show) {
            print lines[n]
            if (++shown >= 400) { print "... (truncated at 400 lines; see Full output)"; exit }
          }
        }
      ' "${run_log}"
      printf '```\n'
    fi
    printf '\n## Full output\n\n```\n'
    sed -n '1,2000p' "${run_log}"
    printf '```\n'
  } >"${report}" || exit 1
  cp "${report}" "${results_dir}/latest.md" || exit 1
  printf 'exported %s\n' "${report#"${PRJ_ROOT}"/}"
  if git add "${report}" "${results_dir}/latest.md" &&
    git commit -q -m "test results: ${stamp} (test.sh ${test_mode}; rc=${status})"; then
    if git push; then
      printf 'pushed %s\n' "${report#"${PRJ_ROOT}"/}"
    else
      printf '%s\n' 'push rejected; rebasing on the remote and retrying' >&2
      if git pull --rebase --autostash && git push; then
        printf 'pushed %s after rebase\n' "${report#"${PRJ_ROOT}"/}"
      else
        printf '%s\n' 'test: could not push results; run: git pull --rebase --autostash && git push' >&2
        exit 1
      fi
    fi
  else
    printf '%s\n' 'test: could not commit results' >&2
    exit 1
  fi
fi
exit "${status}"
