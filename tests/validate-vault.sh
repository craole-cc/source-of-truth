#!/bin/sh
#DOC Verify template directories are skipped only inside the public vault and placement rule.
set -eu
unset SOT_VAULT_ROOT SOT_CONFIG

root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT HUP INT TERM
SOT_CONFIG_HOME="${root}/config"
export SOT_CONFIG_HOME

# Helper to create a valid entry
write_entry() {
  file=$1
  visibility=$2
  type=$3
  mkdir -p "$(dirname "${file}")"
  cat >"${file}" <<EOF
---
id: ${type}-test-entry
type: ${type}
title: Test Entry
created: 2026-11-28
modified: 2026-11-28
author: manual
source_tool: manual
visibility: ${visibility}
lifecycle: active
tags: [test]
---
EOF
}

# 1. validator template exemption: _templates under public/ skipped, _templates under internal/ NOT skipped
case1="${root}/case1"
mkdir -p "${case1}/library/public/folder/_templates/nested" "${case1}/library/internal/_templates"
printf 'invalid template\n' >"${case1}/library/public/folder/_templates/nested/template.md"
PRJ_ROOT="${case1}" "$(dirname "$0")/../build/validate-vault.sh"
printf 'invalid entry\n' >"${case1}/library/internal/_templates/entry.md"
if PRJ_ROOT="${case1}" "$(dirname "$0")/../build/validate-vault.sh" >"${case1}/result"; then
  printf '%s\n' 'Expected a violation outside public templates' >&2
  exit 1
fi
rg -F 'frontmatter: file must begin with --- on the first line' "${case1}/result"
rg -F 'entry.md' "${case1}/result"
printf '%s\n' 'validator template exemption: passed'

# 2. matching directory passes: internal/facts with visibility: internal
case2="${root}/case2"
mkdir -p "${case2}/library/internal/facts"
write_entry "${case2}/library/internal/facts/matching.md" "internal" "fact"
PRJ_ROOT="${case2}" "$(dirname "$0")/../build/validate-vault.sh" >/dev/null
printf '%s\n' 'matching directory: passed'

# 3. public entry in internal/ fails
case3="${root}/case3"
mkdir -p "${case3}/library/internal/facts"
write_entry "${case3}/library/internal/facts/public-in-internal.md" "public" "fact"
if PRJ_ROOT="${case3}" "$(dirname "$0")/../build/validate-vault.sh" >"${case3}/result" 2>&1; then
  printf '%s\n' 'Expected violation for public entry in internal/' >&2
  exit 1
fi
rg -F 'public-in-internal.md' "${case3}/result"
rg -F 'file is in library/internal/ but visibility is public' "${case3}/result"
printf '%s\n' 'public entry in internal: passed'

# 4. internal entry in public/ fails
case4="${root}/case4"
mkdir -p "${case4}/library/public/facts"
write_entry "${case4}/library/public/facts/internal-in-public.md" "internal" "fact"
if PRJ_ROOT="${case4}" "$(dirname "$0")/../build/validate-vault.sh" >"${case4}/result" 2>&1; then
  printf '%s\n' 'Expected violation for internal entry in public/' >&2
  exit 1
fi
rg -F 'internal-in-public.md' "${case4}/result"
rg -F 'file is in library/public/ but visibility is internal' "${case4}/result"
printf '%s\n' 'internal entry in public: passed'

# 5. private entry in internal/ fails
case5="${root}/case5"
mkdir -p "${case5}/library/internal/facts"
write_entry "${case5}/library/internal/facts/private-in-internal.md" "private" "fact"
if PRJ_ROOT="${case5}" "$(dirname "$0")/../build/validate-vault.sh" >"${case5}/result" 2>&1; then
  printf '%s\n' 'Expected violation for private entry in internal/' >&2
  exit 1
fi
rg -F 'private-in-internal.md' "${case5}/result"
rg -F 'file is in library/internal/ but visibility is private' "${case5}/result"
printf '%s\n' 'private entry in internal: passed'

# 6. stray .md file at library/ root fails
case6="${root}/case6"
mkdir -p "${case6}/library"
cat >"${case6}/library/stray.md" <<EOF
---
id: fact-stray
type: fact
title: Stray Entry
created: 2026-11-28
modified: 2026-11-28
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [test]
---
EOF
if PRJ_ROOT="${case6}" "$(dirname "$0")/../build/validate-vault.sh" >"${case6}/result" 2>&1; then
  printf '%s\n' 'Expected violation for stray file at library/ root' >&2
  exit 1
fi
rg -F 'stray.md' "${case6}/result"
rg -F 'file is not under library/public/, library/internal/, or library/private/' "${case6}/result"
printf '%s\n' 'stray file at library root: passed'

# 7. entry with no type subdirectory passes (type directories are not checked)
case7="${root}/case7"
mkdir -p "${case7}/library/internal"
write_entry "${case7}/library/internal/no-type-dir.md" "internal" "fact"
PRJ_ROOT="${case7}" "$(dirname "$0")/../build/validate-vault.sh" >/dev/null
printf '%s\n' 'entry with no type subdirectory: passed'

# 8. an explicitly selected external vault is validated instead of the sample vault
case8="${root}/case8"
mkdir -p "${case8}/library/public" "${case8}/external.vault/public"
printf 'invalid external entry\n' >"${case8}/external.vault/public/invalid.md"
if PRJ_ROOT="${case8}" SOT_VAULT_ROOT="${case8}/external.vault" "$(dirname "$0")/../build/validate-vault.sh" >"${case8}/result"; then
  printf '%s\n' 'Expected a violation in the selected external vault' >&2
  exit 1
fi
rg -F 'external.vault/public/invalid.md' "${case8}/result"
write_entry "${case8}/external.vault/public/invalid.md" "public" "fact"
PRJ_ROOT="${case8}" SOT_VAULT_ROOT="${case8}/external.vault" "$(dirname "$0")/../build/validate-vault.sh" >/dev/null
printf '%s\n' 'selected external vault: passed'

printf "default = 'external'\n[vaults.external]\npath = '%s'\n" "${case8}/external.vault" >"${root}/config.toml"
printf 'invalid external entry\n' >"${case8}/external.vault/public/invalid.md"
if PRJ_ROOT="${case8}" SOT_CONFIG="${root}/config.toml" "$(dirname "$0")/../build/validate-vault.sh" >"${case8}/config-result"; then
  printf '%s\n' 'Expected a violation in the configured external vault' >&2
  exit 1
fi
rg -F 'external.vault/public/invalid.md' "${case8}/config-result"
if PRJ_ROOT="${case8}" "$(dirname "$0")/../build/validate-vault.sh" --config "${root}/config.toml" >"${case8}/explicit-result"; then
  printf '%s\n' 'Expected a violation in the explicitly configured vault' >&2
  exit 1
fi
rg -F 'external.vault/public/invalid.md' "${case8}/explicit-result"
if PRJ_ROOT="${case8}" "$(dirname "$0")/../build/validate-vault.sh" --config "${root}/missing.toml" >"${case8}/missing-result" 2>&1; then
  printf '%s\n' 'Expected a missing explicit config to fail' >&2
  exit 1
fi
rg -F 'could not read the vault config' "${case8}/missing-result"
if PRJ_ROOT="${case8}" SOT_VAULT_ROOT="${case8}/external.vault" SOT_CONFIG="${root}/missing.toml" "$(dirname "$0")/../build/validate-vault.sh" >"${case8}/env-missing-result" 2>&1; then
  printf '%s\n' 'Expected a missing config to fail even with SOT_VAULT_ROOT' >&2
  exit 1
fi
rg -F 'could not read the vault config' "${case8}/env-missing-result"
printf '%s\n' 'configured external vault: passed'

printf '%s\n' 'all placement tests passed'
