#!/bin/sh
#DOC Run the shell regression suites
set -u
: "${PRJ_ROOT:?PRJ_ROOT is not set; source .build/env.sh first}"
test_tmp=$(mktemp -d) || exit 1
trap 'rm -rf "$test_tmp"' EXIT HUP INT TERM
if ! fd -t f -e sh . "$PRJ_ROOT/tests" >"$test_tmp/suites"; then
  printf '%s\n' 'test: could not discover regression suites' >&2
  exit 1
fi
sort "$test_tmp/suites" -o "$test_tmp/suites"
status=0
while IFS= read -r suite; do
  name=${suite#"$PRJ_ROOT"/}
  if sh "$suite" >"$test_tmp/output" 2>&1; then
    printf '%s: passed\n' "$name"
  else
    printf '%s: FAILED\n' "$name"
    cat "$test_tmp/output" >&2
    status=1
  fi
done <"$test_tmp/suites"
exit "$status"
