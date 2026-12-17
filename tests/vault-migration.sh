#!/bin/sh
#DOC Verify the documented external-vault migration contract
set -eu
unset APP_VAULT_ROOT APP_CONFIG

root=$(mktemp -d)
trap 'rm -rf "${root}"' EXIT HUP INT TERM
vault="${root}/external-vault"
original="${root}/original"
mkdir -p "${original}"

write_entry() {
  file=$1
  id=$2
  type=$3
  title=$4
  visibility=$5
  mkdir -p "$(dirname "${file}")"
  cat >"${file}" <<EOF_ENTRY
---
id: ${id}
type: ${type}
title: ${title}
created: 2026-12-03
modified: 2026-12-03
author: manual
source_tool: manual
visibility: ${visibility}
lifecycle: active
tags: [migration, synthetic]
---

Synthetic migration fixture for ${id}.
EOF_ENTRY
}

write_entry "${vault}/public/facts/public-fact.md" fact-public fact 'Public Fact' public
write_entry "${vault}/internal/procedures/internal-procedure.md" procedure-internal procedure 'Internal Procedure' internal
write_entry "${vault}/private/people/private-person.md" person-private person 'Private Person' private
write_entry "${vault}/public/facts/collision.md" fact-legacy-collision fact 'Legacy Collision' public
write_entry "${vault}/public/memory/facts/collision.md" fact-existing-collision fact 'Existing Collision' public
mkdir -p "${vault}/public/_templates"
printf '%s\n' '---' 'Synthetic public template with an unexpanded {{placeholder}}.' >"${vault}/public/_templates/fact.md"
printf '\n%s\n' '[Template](../_templates/fact.md)' >>"${vault}/public/facts/public-fact.md"
test -f "${vault}/public/facts/../_templates/fact.md"

git -C "${vault}" init -q
git -C "${vault}" -c user.name='Migration Test' -c user.email='migration@example.invalid' add \
  public/facts/public-fact.md public/facts/collision.md public/memory/facts/collision.md \
  internal/procedures/internal-procedure.md private/people/private-person.md
git -C "${vault}" -c user.name='Migration Test' -c user.email='migration@example.invalid' commit -qm 'Create synthetic legacy vault'

write_entry "${vault}/internal/facts/untracked-fact.md" fact-untracked fact 'Untracked Fact' internal

cp "${vault}/public/facts/public-fact.md" "${original}/public-fact.md"
cp "${vault}/internal/procedures/internal-procedure.md" "${original}/internal-procedure.md"
cp "${vault}/private/people/private-person.md" "${original}/private-person.md"
cp "${vault}/internal/facts/untracked-fact.md" "${original}/untracked-fact.md"
cp "${vault}/public/_templates/fact.md" "${original}/fact-template.md"
cp "${vault}/public/facts/collision.md" "${original}/legacy-collision.md"
cp "${vault}/public/memory/facts/collision.md" "${original}/existing-collision.md"

# M1 removed the placement rule: folders are organization (schema §2.1), so
# the legacy type-first layout validates and migration reorganizes for
# navigation rather than to satisfy the validator.
if ! cargo run --quiet --locked --manifest-path "$(dirname "$0")/../Cargo.toml" \
  -p xtask --bin validate-vault -- --vault-root "${vault}" >"${root}/legacy-result" 2>&1; then
  cat "${root}/legacy-result" >&2
  printf '%s\n' 'Expected the legacy type-first layout to validate (placement is not judged)' >&2
  exit 1
fi
rg -F 'entries valid' "${root}/legacy-result"

for visibility in public internal private; do
  mkdir -p "${vault}/${visibility}/memory" "${vault}/${visibility}/rules" "${vault}/${visibility}/skills"
done
mkdir -p "${vault}/public/memory/facts" "${vault}/internal/memory/procedures" "${vault}/private/memory/people"
mkdir -p "${vault}/internal/memory/facts"
if git -C "${vault}" mv public/facts/collision.md public/memory/facts/collision.md >"${root}/collision-result" 2>&1; then
  printf '%s\n' 'Expected the tracked destination collision to fail' >&2
  exit 1
fi
cmp "${original}/legacy-collision.md" "${vault}/public/facts/collision.md"
cmp "${original}/existing-collision.md" "${vault}/public/memory/facts/collision.md"
git -C "${vault}" mv public/facts/collision.md public/memory/facts/legacy-collision.md
cmp "${original}/legacy-collision.md" "${vault}/public/memory/facts/legacy-collision.md"
cmp "${original}/existing-collision.md" "${vault}/public/memory/facts/collision.md"
git -C "${vault}" mv public/facts/public-fact.md public/memory/facts/public-fact.md
git -C "${vault}" mv internal/procedures/internal-procedure.md internal/memory/procedures/internal-procedure.md
git -C "${vault}" mv private/people/private-person.md private/memory/people/private-person.md
mv "${vault}/internal/facts/untracked-fact.md" "${vault}/internal/memory/facts/untracked-fact.md"

cmp "${original}/public-fact.md" "${vault}/public/memory/facts/public-fact.md"
test ! -e "${vault}/public/memory/facts/../_templates/fact.md"
python3 - "${vault}/public/memory/facts/public-fact.md" <<'PY'
from pathlib import Path
import sys

path = Path(sys.argv[1])
content = path.read_text(encoding="utf-8")
old = "[Template](../_templates/fact.md)"
assert content.count(old) == 1
path.write_text(content.replace(old, "[Template](../../_templates/fact.md)"), encoding="utf-8")
PY
rg -F '[Template](../../_templates/fact.md)' "${vault}/public/memory/facts/public-fact.md"
test -f "${vault}/public/memory/facts/../../_templates/fact.md"
cmp "${original}/internal-procedure.md" "${vault}/internal/memory/procedures/internal-procedure.md"
cmp "${original}/private-person.md" "${vault}/private/memory/people/private-person.md"
cmp "${original}/untracked-fact.md" "${vault}/internal/memory/facts/untracked-fact.md"
cmp "${original}/fact-template.md" "${vault}/public/_templates/fact.md"
git -C "${vault}" status --short --untracked-files=all >"${root}/migration-status"
rg -F '?? internal/memory/facts/untracked-fact.md' "${root}/migration-status"
rg -F '?? public/_templates/fact.md' "${root}/migration-status"

cargo run --quiet --locked --manifest-path "$(dirname "$0")/../Cargo.toml" \
  -p xtask --bin validate-vault -- --vault-root "${vault}"
printf '%s\n' 'external-vault migration regression: passed'
