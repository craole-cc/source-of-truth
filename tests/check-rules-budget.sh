#!/bin/sh
#DOC Verify the always-on rules byte budget and frontmatter handling.
set -eu
export PYTHONDONTWRITEBYTECODE=1

source_root=$(CDPATH='' cd "$(dirname "$0")/.." && pwd -P)
checker=${source_root}/build/check-rules-budget.py
test_base=$(mktemp -d)
trap 'rm -rf "$test_base"' EXIT HUP INT TERM
library=${test_base}/library
mkdir -p "${library}/public/rules/rust" "${library}/internal/rules/common" "${library}/public/memory"

cat >"${library}/public/rules/rust/core.md" <<'EOF'
---
always: true
---
short core
EOF
cat >"${library}/internal/rules/common/extra.md" <<'EOF'
---
always: false
---
This rule is not always delivered.
EOF
cat >"${library}/public/memory/note.md" <<'EOF'
---
always: true
---
Memory is not a rule.
EOF

python3 "${checker}" --library "${library}" --max-bytes 100 >"${test_base}/pass"
rg -F 'always-on rules:' "${test_base}/pass" >/dev/null
if python3 "${checker}" --library "${library}" --max-bytes 10 >"${test_base}/fail" 2>&1; then
  printf '%s\n' 'Expected an over-budget always-on rule to fail.' >&2
  exit 1
fi
rg -F 'UTF-8 source bytes' "${test_base}/fail" >/dev/null

cat >"${library}/public/rules/rust/core.md" <<'EOF'
---
always: maybe
---
EOF
if python3 "${checker}" --library "${library}" >"${test_base}/invalid" 2>&1; then
  printf '%s\n' 'Expected malformed always metadata to fail closed.' >&2
  exit 1
fi
rg -F 'must be one canonical' "${test_base}/invalid" >/dev/null

printf '%s\n' 'always-on rules budget and metadata: passed'
