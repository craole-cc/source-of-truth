#!/bin/sh
#DOC Verify the always-on rules byte and token budgets and frontmatter handling.
set -eu
source_root=$(CDPATH='' cd "$(dirname "$0")/.." && pwd -P)
checker() {
  cargo run --quiet --manifest-path "${source_root}/Cargo.toml" -p sot-xtask --bin check-rules-budget --locked -- "$@"
}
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

checker --library "${library}" --max-bytes 100 >"${test_base}/pass"
rg -F 'always-on rules:' "${test_base}/pass" >/dev/null
rg -F 'o200k_base tokens' "${test_base}/pass" >/dev/null
if checker --library "${library}" --max-bytes 10 >"${test_base}/fail" 2>&1; then
  printf '%s\n' 'Expected an over-budget always-on rule to fail.' >&2
  exit 1
fi
rg -F 'UTF-8 source bytes' "${test_base}/fail" >/dev/null

long_rule_body=$(printf '%050d' 0 | tr 0 x)
printf '%s\n' '---' 'always: true' '---' "${long_rule_body}" >"${library}/public/rules/rust/core.md"
if checker --library "${library}" --max-bytes 1000 --max-tokens 1 >"${test_base}/token-fail" 2>&1; then
  printf '%s\n' 'Expected an over-budget always-on rule token count to fail.' >&2
  exit 1
fi
rg -F 'o200k_base tokens; maximum is 1' "${test_base}/token-fail" >/dev/null

if TIKTOKEN_CACHE_DIR="${test_base}/missing-tokenizer-cache" \
  checker --library "${library}" >"${test_base}/missing-tokenizer" 2>&1; then
  printf '%s\n' 'Expected a missing tokenizer cache to fail closed.' >&2
  exit 1
fi
rg -F 'cannot resolve the pinned o200k_base tokenizer cache' "${test_base}/missing-tokenizer" >/dev/null
# The Rust unit test exercises the corrupted vocabulary digest without altering the immutable cache.
cargo test --quiet --manifest-path "${source_root}/Cargo.toml" -p sot-xtask --bin check-rules-budget --locked

cat >"${library}/public/rules/rust/core.md" <<'EOF'
---
always: maybe
---
EOF
if checker --library "${library}" >"${test_base}/invalid" 2>&1; then
  printf '%s\n' 'Expected malformed always metadata to fail closed.' >&2
  exit 1
fi
rg -F 'must be one canonical' "${test_base}/invalid" >/dev/null

# The production wrapper must use the application's selected vault, including
# configured external paths and the environment override's precedence.
configured=${test_base}/configured
override=${test_base}/override
mkdir -p "${configured}/public/rules/rust" "${override}/public/rules/rust"
printf '%s\n' '---' 'always: true' '---' >"${configured}/public/rules/rust/core.md"
printf '%2049s\n' '' | tr ' ' x >>"${configured}/public/rules/rust/core.md"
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
