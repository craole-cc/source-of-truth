#!/bin/sh
#DOC Verify the always-on rules byte and token budgets and frontmatter handling.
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
rg -F 'o200k_base tokens' "${test_base}/pass" >/dev/null
if python3 "${checker}" --library "${library}" --max-bytes 10 >"${test_base}/fail" 2>&1; then
  printf '%s\n' 'Expected an over-budget always-on rule to fail.' >&2
  exit 1
fi
rg -F 'UTF-8 source bytes' "${test_base}/fail" >/dev/null

long_rule_body=$(python3 -c 'print("x" * 50)')
printf '%s\n' '---' 'always: true' '---' "${long_rule_body}" >"${library}/public/rules/rust/core.md"
if python3 "${checker}" --library "${library}" --max-bytes 1000 --max-tokens 1 >"${test_base}/token-fail" 2>&1; then
  printf '%s\n' 'Expected an over-budget always-on rule token count to fail.' >&2
  exit 1
fi
rg -F 'o200k_base tokens; maximum is 1' "${test_base}/token-fail" >/dev/null

mkdir -p "${test_base}/python-stub"
printf '%s\n' "from pathlib import Path" "Path(r'${test_base}/tokenizer-imported').touch()" >"${test_base}/python-stub/tiktoken.py"
if PYTHONPATH="${test_base}/python-stub" TIKTOKEN_CACHE_DIR="${test_base}/missing-tokenizer-cache" \
  python3 "${checker}" --library "${library}" >"${test_base}/missing-tokenizer" 2>&1; then
  printf '%s\n' 'Expected a missing tokenizer cache to fail closed.' >&2
  exit 1
fi
rg -F 'cannot resolve the pinned o200k_base tokenizer cache' "${test_base}/missing-tokenizer" >/dev/null
if test -e "${test_base}/tokenizer-imported"; then
  printf '%s\n' 'The checker imported tiktoken before validating its offline cache.' >&2
  exit 1
fi

if PYTHONPATH="${test_base}/python-stub" python3 - "${checker}" >"${test_base}/corrupt-tokenizer" 2>&1 <<'PY'; then
import runpy
import sys

checker = runpy.run_path(sys.argv[1])
checker["tokenizer_encoding"].__globals__["TOKENIZER_SHA256"] = "0" * 64
checker["tokenizer_encoding"]()
PY
  printf '%s\n' 'Expected a tokenizer cache hash mismatch to fail closed.' >&2
  exit 1
fi
rg -F 'does not match its pinned SHA-256' "${test_base}/corrupt-tokenizer" >/dev/null
if test -e "${test_base}/tokenizer-imported"; then
  printf '%s\n' 'The checker imported tiktoken before rejecting a corrupt cache.' >&2
  exit 1
fi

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

# The production wrapper must use the application's selected vault, including
# configured external paths and the environment override's precedence.
configured=${test_base}/configured
override=${test_base}/override
mkdir -p "${configured}/public/rules/rust" "${override}/public/rules/rust"
python3 - "${configured}/public/rules/rust/core.md" <<'PY'
from pathlib import Path
import sys

Path(sys.argv[1]).write_text('---\nalways: true\n---\n' + 'x' * 2049 + '\n')
PY
printf '%s\n' '---' 'always: true' '---' 'short' >"${override}/public/rules/rust/core.md"
printf "default = 'external'\n[vaults.external]\npath = '%s'\n" "${configured}" >"${test_base}/config.toml"
if env -u SOT_VAULT_ROOT PRJ_ROOT="${source_root}" SOT_CONFIG="${test_base}/config.toml" \
  "${source_root}/build/check-rules-budget.sh" >"${test_base}/configured-result" 2>&1; then
  printf '%s\n' 'Expected the configured external vault to exceed the budget.' >&2
  exit 1
fi
rg -F "${configured}/public/rules/rust/core.md" "${test_base}/configured-result" >/dev/null
PRJ_ROOT="${source_root}" SOT_CONFIG="${test_base}/config.toml" SOT_VAULT_ROOT="${override}" \
  "${source_root}/build/check-rules-budget.sh" >"${test_base}/override-result"
rg -F 'always-on rules:' "${test_base}/override-result" >/dev/null
if PRJ_ROOT="${source_root}" SOT_CONFIG="${test_base}/missing.toml" SOT_VAULT_ROOT="${override}" \
  "${source_root}/build/check-rules-budget.sh" >"${test_base}/missing-result" 2>&1; then
  printf '%s\n' 'Expected a missing config to fail even with a vault override.' >&2
  exit 1
fi
rg -F 'could not read the vault config' "${test_base}/missing-result" >/dev/null

printf '%s\n' 'always-on rules budget and metadata: passed'
