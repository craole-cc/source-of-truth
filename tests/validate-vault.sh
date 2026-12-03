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

write_skill() {
  file=$1
  visibility=$2
  id=$3
  companion=${4:-}
  body=${5:-Synthetic skill content.}
  mkdir -p "$(dirname "${file}")"
  cat >"${file}" <<EOF
---
id: ${id}
type: skill
title: Test Skill
created: 2026-11-28
modified: 2026-11-28
author: manual
source_tool: manual
visibility: ${visibility}
lifecycle: active
tags: [test]
description: Use for synthetic validation tests.
tools: [shell]
agents: [codex]
secrets: [TEST_TOKEN]
version: 1
status: active
EOF
  if [ -n "${companion}" ]; then
    printf 'companion: %s\n' "${companion}" >>"${file}"
  fi
  printf '%s\n' '---' "${body}" >>"${file}"
}

set_skill_list() {
  skill_file=$1
  skill_field=$2
  skill_value=$3
  skill_form=$4
  awk -v field="${skill_field}" -v value="${skill_value}" -v form="${skill_form}" '
    $0 ~ "^" field ":" {
      if (form == "block") {
        print field ":"
        print "  - " value
      } else print field ": [" value "]"
      next
    }
    { print }
  ' "${skill_file}" >"${skill_file}.tmp"
  mv "${skill_file}.tmp" "${skill_file}"
}

# 1. validator template exemption: _templates under public/ skipped, _templates under internal/ NOT skipped
case1="${root}/case1"
mkdir -p "${case1}/library/public/_templates/nested" "${case1}/library/internal/_templates"
printf 'invalid template\n' >"${case1}/library/public/_templates/nested/template.md"
PRJ_ROOT="${case1}" "$(dirname "$0")/../build/validate-vault.sh"
printf 'invalid entry\n' >"${case1}/library/internal/_templates/entry.md"
if PRJ_ROOT="${case1}" "$(dirname "$0")/../build/validate-vault.sh" >"${case1}/result"; then
  printf '%s\n' 'Expected a violation outside public templates' >&2
  exit 1
fi
rg -F 'frontmatter: file must begin with --- on the first line' "${case1}/result"
rg -F 'entry.md' "${case1}/result"
mkdir -p "${case1}/library/public/memory/_templates"
printf 'invalid entry\n' >"${case1}/library/public/memory/_templates/entry.md"
if PRJ_ROOT="${case1}" "$(dirname "$0")/../build/validate-vault.sh" >"${case1}/nested-result"; then
  printf '%s\n' 'Expected a violation for a nested templates directory' >&2
  exit 1
fi
rg -F 'public/memory/_templates/entry.md' "${case1}/nested-result"
printf '%s\n' 'validator template exemption: passed'

# Hidden Markdown in public directories must still satisfy visibility checks.
hidden_case="${root}/hidden"
write_entry "${hidden_case}/library/public/memory/.private.md" "private" "fact"
write_entry "${hidden_case}/library/public/memory/.meta/entry.md" "internal" "fact"
if PRJ_ROOT="${hidden_case}" "$(dirname "$0")/../build/validate-vault.sh" >"${hidden_case}/result"; then
  printf '%s\n' 'Expected visibility violations in hidden public paths' >&2
  exit 1
fi
rg -F 'public/memory/.private.md: visibility:' "${hidden_case}/result"
rg -F 'public/memory/.meta/entry.md: visibility:' "${hidden_case}/result"
printf '%s\n' 'hidden public entries: passed'

# Public interfaces must not resolve symlinks into another visibility level.
link_case="${root}/links"
write_entry "${link_case}/library/private/memory/secret.md" "private" "fact"
mkdir -p "${link_case}/library/public/memory" "${link_case}/library/public/_templates"
ln -s "${link_case}/library/private/memory/secret.md" "${link_case}/library/public/memory/link.md"
ln -s "${link_case}/library/private/memory" "${link_case}/library/public/memory/linked-dir"
ln -s "${link_case}/library/private/memory/secret.md" "${link_case}/library/public/_templates/link.md"
if PRJ_ROOT="${link_case}" "$(dirname "$0")/../build/validate-vault.sh" >"${link_case}/result"; then
  printf '%s\n' 'Expected public symlinks to be rejected' >&2
  exit 1
fi
rg -F 'public/memory/link.md: visibility: symlinks are not allowed in public/' "${link_case}/result"
rg -F 'public/memory/linked-dir: visibility: symlinks are not allowed in public/' "${link_case}/result"
rg -F 'public/_templates/link.md: visibility: symlinks are not allowed in public/' "${link_case}/result"
printf '%s\n' 'public symlinks: passed'

# 2. matching directory passes: internal/facts with visibility: internal
case2="${root}/case2"
mkdir -p "${case2}/library/internal/memory/facts"
write_entry "${case2}/library/internal/memory/facts/matching.md" "internal" "fact"
sed -i 's/id: fact-test-entry/id: fact-example--legacy/' "${case2}/library/internal/memory/facts/matching.md"
PRJ_ROOT="${case2}" "$(dirname "$0")/../build/validate-vault.sh" >/dev/null
python3 - "${case2}/library/internal/memory/facts/matching.md" <<'PY'
import sys
from pathlib import Path

path = Path(sys.argv[1])
text = path.read_text(encoding="utf-8")
text = text.replace(
    "tags: [test]\n",
    "tags: [test]\n"
    "tools: [null, true, 17]\n"
    "agents:\n"
    "  - false\n"
    "secrets: [17]\n",
)
path.write_text(text, encoding="utf-8")
PY
PRJ_ROOT="${case2}" "$(dirname "$0")/../build/validate-vault.sh" >/dev/null
printf '%s\n' 'legacy IDs and non-skill list fields: passed'
printf '%s\n' 'matching directory: passed'

# 3. public entry in internal/ fails
case3="${root}/case3"
mkdir -p "${case3}/library/internal/memory/facts"
write_entry "${case3}/library/internal/memory/facts/public-in-internal.md" "public" "fact"
if PRJ_ROOT="${case3}" "$(dirname "$0")/../build/validate-vault.sh" >"${case3}/result" 2>&1; then
  printf '%s\n' 'Expected violation for public entry in internal/' >&2
  exit 1
fi
rg -F 'public-in-internal.md' "${case3}/result"
rg -F 'file is in library/internal/ but visibility is public' "${case3}/result"
printf '%s\n' 'public entry in internal: passed'

# 4. internal entry in public/ fails
case4="${root}/case4"
mkdir -p "${case4}/library/public/memory/facts"
write_entry "${case4}/library/public/memory/facts/internal-in-public.md" "internal" "fact"
if PRJ_ROOT="${case4}" "$(dirname "$0")/../build/validate-vault.sh" >"${case4}/result" 2>&1; then
  printf '%s\n' 'Expected violation for internal entry in public/' >&2
  exit 1
fi
rg -F 'internal-in-public.md' "${case4}/result"
rg -F 'file is in library/public/ but visibility is internal' "${case4}/result"
printf '%s\n' 'internal entry in public: passed'

# 5. private entry in internal/ fails
case5="${root}/case5"
mkdir -p "${case5}/library/internal/memory/facts"
write_entry "${case5}/library/internal/memory/facts/private-in-internal.md" "private" "fact"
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

# 7. entry directly under visibility is rejected
case7="${root}/case7"
mkdir -p "${case7}/library/internal"
write_entry "${case7}/library/internal/no-type-dir.md" "internal" "fact"
if PRJ_ROOT="${case7}" "$(dirname "$0")/../build/validate-vault.sh" >"${case7}/result"; then
  printf '%s\n' 'Expected a placement violation' >&2
  exit 1
fi
rg -F 'placement: entry must be under internal/memory/' "${case7}/result"

# 8. an explicitly selected external vault is validated instead of the sample vault
case8="${root}/case8"
mkdir -p "${case8}/library/public" "${case8}/external.vault/public/memory"
printf 'invalid external entry\n' >"${case8}/external.vault/public/memory/invalid.md"
if PRJ_ROOT="${case8}" SOT_VAULT_ROOT="${case8}/external.vault" "$(dirname "$0")/../build/validate-vault.sh" >"${case8}/result"; then
  printf '%s\n' 'Expected a violation in the selected external vault' >&2
  exit 1
fi
rg -F 'external.vault/public/memory/invalid.md' "${case8}/result"
write_entry "${case8}/external.vault/public/memory/invalid.md" "public" "fact"
PRJ_ROOT="${case8}" SOT_VAULT_ROOT="${case8}/external.vault" "$(dirname "$0")/../build/validate-vault.sh" >/dev/null
printf '%s\n' 'selected external vault: passed'

printf "default = 'external'\n[vaults.external]\npath = '%s'\n" "${case8}/external.vault" >"${root}/config.toml"
printf 'invalid external entry\n' >"${case8}/external.vault/public/memory/invalid.md"
if PRJ_ROOT="${case8}" SOT_CONFIG="${root}/config.toml" "$(dirname "$0")/../build/validate-vault.sh" >"${case8}/config-result"; then
  printf '%s\n' 'Expected a violation in the configured external vault' >&2
  exit 1
fi
rg -F 'external.vault/public/memory/invalid.md' "${case8}/config-result"
if PRJ_ROOT="${case8}" "$(dirname "$0")/../build/validate-vault.sh" --config "${root}/config.toml" >"${case8}/explicit-result"; then
  printf '%s\n' 'Expected a violation in the explicitly configured vault' >&2
  exit 1
fi
rg -F 'external.vault/public/memory/invalid.md' "${case8}/explicit-result"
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

case9="${root}/case9"
mkdir -p "${case9}/library/public/rules/rust"
write_entry "${case9}/library/public/rules/rust/example.md" "public" "rule"
python3 - "${case9}/library/public/rules/rust/example.md" <<'PY'
import sys
from pathlib import Path
path = Path(sys.argv[1])
text = path.read_text().replace('tags: [test]', 'tags: [test]\nscope: {languages: [rust], projects: [source-of-truth, example-project]}\nsummary: Prefer readable code\nalways: false\nversion: 1')
path.write_text(text)
PY
PRJ_ROOT="${case9}" "$(dirname "$0")/../build/validate-vault.sh" >/dev/null
cp "${case9}/library/public/rules/rust/example.md" "${case9}/valid-rule"
for invalid_scope in 'scope:' 'scope: {garbage}' 'scope: {languages: rust}' 'scope: {unknown: [rust]}' 'scope: {languages: [rust],}' 'scope: {projects: source-of-truth}' 'scope: {projects: [SourceOfTruth]}'; do
  awk -v replacement="${invalid_scope}" '/^scope:/ { print replacement; next } { print }' "${case9}/valid-rule" >"${case9}/library/public/rules/rust/example.md"
  if PRJ_ROOT="${case9}" "$(dirname "$0")/../build/validate-vault.sh" >"${case9}/result"; then
    printf 'Expected invalid scope to fail: %s\n' "${invalid_scope}" >&2
    exit 1
  fi
  rg -F 'scope: rule requires a mapping' "${case9}/result"
done
awk '/^scope:/ { print "scope:"; print "  languages:"; print "    - rust"; print "    - nix"; print "  paths: [controller/*]"; next } { print }' "${case9}/valid-rule" >"${case9}/library/public/rules/rust/example.md"
PRJ_ROOT="${case9}" "$(dirname "$0")/../build/validate-vault.sh" >/dev/null
awk '/^scope:/ { print "scope:"; print "  languages: rust"; next } { print }' "${case9}/valid-rule" >"${case9}/library/public/rules/rust/example.md"
if PRJ_ROOT="${case9}" "$(dirname "$0")/../build/validate-vault.sh" >"${case9}/result"; then
  printf '%s\n' 'Expected non-list nested scope to fail' >&2
  exit 1
fi
rg -F 'scope: rule requires a mapping' "${case9}/result"
awk '/^scope:/ { print; print "enforced_by: clippy"; next } { print }' "${case9}/valid-rule" >"${case9}/library/public/rules/rust/example.md"
if PRJ_ROOT="${case9}" "$(dirname "$0")/../build/validate-vault.sh" >"${case9}/result"; then
  printf '%s\n' 'Expected non-list enforced_by to fail' >&2
  exit 1
fi
rg -F 'enforced_by: must be a list of tool names' "${case9}/result"
cp "${case9}/valid-rule" "${case9}/library/public/rules/rust/example.md"
sed -i '/^summary:/d' "${case9}/library/public/rules/rust/example.md"
if PRJ_ROOT="${case9}" "$(dirname "$0")/../build/validate-vault.sh" >"${case9}/result"; then
  printf '%s\n' 'Expected a missing rule summary violation' >&2
  exit 1
fi
rg -F 'summary: rule requires a non-empty single-line summary' "${case9}/result"
mkdir -p "${case9}/library/public/memory"
mv "${case9}/library/public/rules/rust/example.md" "${case9}/library/public/memory/example.md"
if PRJ_ROOT="${case9}" "$(dirname "$0")/../build/validate-vault.sh" >"${case9}/result"; then
  printf '%s\n' 'Expected a rule placement violation' >&2
  exit 1
fi
rg -F 'placement: entry must be under public/rules/' "${case9}/result"

case10="${root}/case10"
write_entry "${case10}/library/internal/memory/secret.md" "internal" "fact"
printf '%s%s\n' 'ghp_' 'ABCDEFGHIJKLMNOPQRSTUVWX' >>"${case10}/library/internal/memory/secret.md"
if PRJ_ROOT="${case10}" "$(dirname "$0")/../build/validate-vault.sh" >"${case10}/result"; then
  printf '%s\n' 'Expected a potential secret violation' >&2
  exit 1
fi
rg -F 'secrets: possible private key or provider token' "${case10}/result"

# Skill metadata and private companion references are validated using a synthetic vault.
skill_case="${root}/skills"
write_skill "${skill_case}/library/private/skills/private-companion.md" private skill-private-companion
write_skill "${skill_case}/library/public/skills/public-skill.md" public skill-public-example skill-private-companion
PRJ_ROOT="${skill_case}" "$(dirname "$0")/../build/validate-vault.sh" >/dev/null
printf '%s\n' 'valid private skill companion: passed'

private_body='This synthetic private companion body is deliberately substantial enough to exercise the exact full-body disclosure check.
It spans two lines so the validator tests internal newlines as well as line-ending normalization.'
write_skill "${skill_case}/library/private/skills/private-companion.md" private skill-private-companion "" "${private_body}"
write_skill "${skill_case}/library/public/skills/public-skill.md" public skill-public-example skill-private-companion "Public instructions. ${private_body} Additional public instructions."
if PRJ_ROOT="${skill_case}" "$(dirname "$0")/../build/validate-vault.sh" >"${skill_case}/result"; then
  printf '%s\n' 'Expected an exact private companion body in a public skill to fail' >&2
  exit 1
fi
rg -F 'public/skills/public-skill.md: companion: body contains a full private companion body' "${skill_case}/result" >/dev/null
if rg -F "${private_body}" "${skill_case}/result" >/dev/null; then
  printf '%s\n' 'Validator output must not include private companion text' >&2
  exit 1
fi
printf '%s\n' 'exact private companion body disclosure: passed'

write_skill "${skill_case}/library/public/skills/public-skill.md" public skill-public-example skill-private-companion "Public instructions. This synthetic private companion body is deliberately substantial enough to exercise an exact full-body disclosure check. Additional public instructions."
PRJ_ROOT="${skill_case}" "$(dirname "$0")/../build/validate-vault.sh" >/dev/null
printf '%s\n' 'near-match companion body: passed'

chunk_skill_case="${root}/chunked-skill-body"
chunk_prefix=$(python3 -c 'import sys; print("P" * (8192 - len(sys.argv[1].encode()) // 2))' "${private_body}")
write_skill "${chunk_skill_case}/library/private/skills/private-companion.md" private skill-private-companion "" "${private_body}"
write_skill "${chunk_skill_case}/library/public/skills/public-skill.md" public skill-public-example skill-private-companion "${chunk_prefix}${private_body}"
if PRJ_ROOT="${chunk_skill_case}" "$(dirname "$0")/../build/validate-vault.sh" >"${chunk_skill_case}/result"; then
  printf '%s\n' 'Expected a private body spanning a scan chunk to fail' >&2
  exit 1
fi
rg -F 'public/skills/public-skill.md: companion: body contains a full private companion body' "${chunk_skill_case}/result" >/dev/null
if rg -F "${private_body}" "${chunk_skill_case}/result" >/dev/null; then
  printf '%s\n' 'Chunked match output must not include private companion text' >&2
  exit 1
fi
printf '%s\n' 'companion body across scan chunk: passed'

crlf_skill_case="${root}/crlf-skill-body"
write_skill "${crlf_skill_case}/library/private/skills/private-companion.md" private skill-private-companion "" "${private_body}"
python3 - "${crlf_skill_case}/library/private/skills/private-companion.md" <<'PY'
from pathlib import Path
import sys

path = Path(sys.argv[1])
path.write_bytes(path.read_bytes().replace(b"\n", b"\r\n"))
PY
write_skill "${crlf_skill_case}/library/public/skills/public-skill.md" public skill-public-example skill-private-companion "${private_body}"
if PRJ_ROOT="${crlf_skill_case}" "$(dirname "$0")/../build/validate-vault.sh" >"${crlf_skill_case}/result"; then
  printf '%s\n' 'Expected a line-ending-normalized private body match to fail' >&2
  exit 1
fi
rg -F 'public/skills/public-skill.md: companion: body contains a full private companion body' "${crlf_skill_case}/result" >/dev/null
printf '%s\n' 'companion body line-ending normalization: passed'

oversized_skill_case="${root}/oversized-skill-body"
oversized_body=$(python3 -c 'print("x" * 65_530 + "OVERSIZE-CANARY")')
write_skill "${oversized_skill_case}/library/private/skills/private-companion.md" private skill-private-companion "" "${oversized_body}"
write_skill "${oversized_skill_case}/library/public/skills/public-skill.md" public skill-public-only skill-private-companion
if PRJ_ROOT="${oversized_skill_case}" "$(dirname "$0")/../build/validate-vault.sh" >"${oversized_skill_case}/result"; then
  printf '%s\n' 'Expected an oversized resolved private body to fail closed' >&2
  exit 1
fi
rg -F 'public/skills/public-skill.md: companion: private body exceeds the 65536-byte exact-copy check limit' "${oversized_skill_case}/result" >/dev/null
if rg -F 'OVERSIZE-CANARY' "${oversized_skill_case}/result" >/dev/null; then
  printf '%s\n' 'Oversized private body text must not appear in validator output' >&2
  exit 1
fi
printf '%s\n' 'oversized companion body fails closed: passed'

public_only_skill_case="${root}/public-only-skills"
write_skill "${public_only_skill_case}/library/public/skills/public-skill.md" public skill-public-only skill-private-companion
PRJ_ROOT="${public_only_skill_case}" "$(dirname "$0")/../build/validate-vault.sh" >/dev/null
printf '%s\n' 'unresolved companion in public-only vault: passed'

skill_scalar_case="${root}/skill-scalars"
write_skill "${skill_scalar_case}/library/public/skills/inline-null.md" public skill-inline-null
set_skill_list "${skill_scalar_case}/library/public/skills/inline-null.md" tools null inline
write_skill "${skill_scalar_case}/library/public/skills/inline-true.md" public skill-inline-true
set_skill_list "${skill_scalar_case}/library/public/skills/inline-true.md" agents true inline
write_skill "${skill_scalar_case}/library/public/skills/inline-number.md" public skill-inline-number
set_skill_list "${skill_scalar_case}/library/public/skills/inline-number.md" secrets 17 inline
write_skill "${skill_scalar_case}/library/public/skills/block-null.md" public skill-block-null
set_skill_list "${skill_scalar_case}/library/public/skills/block-null.md" tools null block
write_skill "${skill_scalar_case}/library/public/skills/block-true.md" public skill-block-true
set_skill_list "${skill_scalar_case}/library/public/skills/block-true.md" agents true block
write_skill "${skill_scalar_case}/library/public/skills/block-number.md" public skill-block-number
set_skill_list "${skill_scalar_case}/library/public/skills/block-number.md" secrets 17 block
write_skill "${skill_scalar_case}/library/public/skills/quoted-scalars.md" public skill-quoted-scalars
set_skill_list "${skill_scalar_case}/library/public/skills/quoted-scalars.md" tools '"null", '\''true'\'', "17"' inline
write_skill "${skill_scalar_case}/library/public/skills/quoted-comma-inline.md" public skill-quoted-comma-inline
set_skill_list "${skill_scalar_case}/library/public/skills/quoted-comma-inline.md" tools '"browser, shell", "another, tool"' inline
write_skill "${skill_scalar_case}/library/public/skills/quoted-block-scalars.md" public skill-quoted-block-scalars
set_skill_list "${skill_scalar_case}/library/public/skills/quoted-block-scalars.md" tools '"null"' block
set_skill_list "${skill_scalar_case}/library/public/skills/quoted-block-scalars.md" agents "'true'" block
set_skill_list "${skill_scalar_case}/library/public/skills/quoted-block-scalars.md" secrets '"17"' block
write_skill "${skill_scalar_case}/library/public/skills/quoted-comma-block.md" public skill-quoted-comma-block
set_skill_list "${skill_scalar_case}/library/public/skills/quoted-comma-block.md" tools '"browser, shell"' block
write_skill "${skill_scalar_case}/library/public/skills/invalid-double-hyphen.md" public skill-example--legacy
if PRJ_ROOT="${skill_scalar_case}" "$(dirname "$0")/../build/validate-vault.sh" >"${skill_scalar_case}/result"; then
  printf '%s\n' 'Expected unquoted YAML scalars to fail string-list validation' >&2
  exit 1
fi
if ! rg -F 'skill requires a string list' "${skill_scalar_case}/result" >/dev/null; then
  printf '%s\n' 'Expected unquoted YAML scalars to fail string-list validation' >&2
  exit 1
fi
if rg -F 'quoted-' "${skill_scalar_case}/result"; then
  printf '%s\n' 'Expected quoted YAML values, including commas, to remain strings' >&2
  exit 1
fi
rg -F 'inline-null.md: tools: skill requires a string list' "${skill_scalar_case}/result"
rg -F 'inline-true.md: agents: skill requires a string list' "${skill_scalar_case}/result"
rg -F 'inline-number.md: secrets: skill requires a string list' "${skill_scalar_case}/result"
rg -F 'block-null.md: tools: skill requires a string list' "${skill_scalar_case}/result"
rg -F 'block-true.md: agents: skill requires a string list' "${skill_scalar_case}/result"
rg -F 'block-number.md: secrets: skill requires a string list' "${skill_scalar_case}/result"
rg -F 'invalid-double-hyphen.md: id: skill IDs must use a lowercase hyphen-separated slug' "${skill_scalar_case}/result"
printf '%s\n' 'skill string-list scalar types: passed'

write_skill "${skill_case}/library/internal/skills/internal-companion.md" internal skill-internal-companion
write_skill "${skill_case}/library/public/skills/wrong-visibility.md" public skill-wrong-visibility skill-internal-companion
if PRJ_ROOT="${skill_case}" "$(dirname "$0")/../build/validate-vault.sh" >"${skill_case}/result"; then
  printf '%s\n' 'Expected a non-private companion to fail' >&2
  exit 1
fi
rg -F 'companion: skill-internal-companion must identify a private skill' "${skill_case}/result"
rm "${skill_case}/library/public/skills/wrong-visibility.md"

write_skill "${skill_case}/library/public/skills/invalid-name.md" public skill-invalid-name 'person@example.com'
if PRJ_ROOT="${skill_case}" "$(dirname "$0")/../build/validate-vault.sh" >"${skill_case}/result"; then
  printf '%s\n' 'Expected a sensitive companion value to fail its ID shape' >&2
  exit 1
fi
rg -F 'companion: must be the ID of a private skill' "${skill_case}/result"
rm "${skill_case}/library/public/skills/invalid-name.md"

sed -i '/^description:/d; /^tools:/d; /^status:/d' "${skill_case}/library/public/skills/public-skill.md"
if PRJ_ROOT="${skill_case}" "$(dirname "$0")/../build/validate-vault.sh" >"${skill_case}/result"; then
  printf '%s\n' 'Expected missing skill fields to fail' >&2
  exit 1
fi
rg -F 'description: skill requires a non-empty single-line description' "${skill_case}/result"
rg -F 'tools: skill requires a string list' "${skill_case}/result"
rg -F 'status: must be draft, active, or deprecated' "${skill_case}/result"

mkdir -p "${skill_case}/library/private/memory"
mv "${skill_case}/library/private/skills/private-companion.md" "${skill_case}/library/private/memory/private-companion.md"
if PRJ_ROOT="${skill_case}" "$(dirname "$0")/../build/validate-vault.sh" >"${skill_case}/result"; then
  printf '%s\n' 'Expected a skill entry under memory/ to fail placement' >&2
  exit 1
fi
rg -F 'placement: entry must be under private/skills/' "${skill_case}/result"

printf '%s\n' 'all placement tests passed'
