#!/bin/sh
#DOC Verify template skipping, frontmatter contracts, and the flat-vault visibility rule.
set -eu
unset APP_VAULT_ROOT APP_CONFIG

root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT HUP INT TERM
APP_CONFIG_HOME="${root}/config"
export APP_CONFIG_HOME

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

write_bundle() {
  vault=$1
  visibility=$2
  name=$3
  companion=${4:-}
  bundle="${vault}/notes/${visibility}/skills/${name}"
  mkdir -p "${bundle}"
  python3 - "${bundle}" "${visibility}" "${name}" "${companion}" <<'PY'
import json
from pathlib import Path
import sys

bundle = Path(sys.argv[1])
visibility = sys.argv[2]
name = sys.argv[3]
companion = sys.argv[4]
record = {
    "id": f"skill-{name}",
    "type": "skill",
    "title": f"{name} test skill",
    "created": "2026-12-03",
    "modified": "2026-12-03",
    "author": "manual",
    "source_tool": "manual",
    "visibility": visibility,
    "lifecycle": "active",
    "tags": ["synthetic"],
    "version": 1,
    "status": "active",
    "tools": [],
    "agents": ["codex"],
    "secrets": [],
}
if companion:
    record["companion"] = companion
encoded = json.dumps(record, sort_keys=True, separators=(",", ":"))
yaml_string = "'" + encoded.replace("'", "''") + "'"
(bundle / "SKILL.md").write_text(
    "---\n"
    f"name: {name}\n"
    f"description: Synthetic {name} workflow for validation.\n"
    "metadata:\n"
    f"  sot: {yaml_string}\n"
    "---\n\n"
    "# Synthetic skill\n\n"
    "Follow the included reference.\n",
    encoding="utf-8",
)
PY
}

set_bundle_sot_fields() {
  bundle_skill=$1
  updates=$2
  python3 - "${bundle_skill}" "${updates}" <<'PY'
import json
from pathlib import Path
import sys

path = Path(sys.argv[1])
updates = json.loads(sys.argv[2])
lines = path.read_text(encoding="utf-8").splitlines()
for index, line in enumerate(lines):
    if line.startswith("  sot: '"):
        record = json.loads(line[len("  sot: '"):-1])
        record.update(updates)
        lines[index] = "  sot: '" + json.dumps(record, sort_keys=True, separators=(",", ":")) + "'"
        break
else:
    raise SystemExit("missing metadata in test fixture")
path.write_text("\n".join(lines) + "\n", encoding="utf-8")
PY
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
mkdir -p "${case1}/notes/public/_templates/nested" "${case1}/notes/internal/_templates"
printf 'invalid template\n' >"${case1}/notes/public/_templates/nested/template.md"
PRJ_ROOT="${case1}" "$(dirname "$0")/../build/validate-vault.sh"
printf 'invalid entry\n' >"${case1}/notes/internal/_templates/entry.md"
if PRJ_ROOT="${case1}" "$(dirname "$0")/../build/validate-vault.sh" >"${case1}/result"; then
  printf '%s\n' 'Expected a violation outside public templates' >&2
  exit 1
fi
rg -F 'frontmatter: file must begin with --- on the first line' "${case1}/result"
rg -F 'entry.md' "${case1}/result"
mkdir -p "${case1}/notes/public/memory/_templates"
printf 'invalid entry\n' >"${case1}/notes/public/memory/_templates/entry.md"
if PRJ_ROOT="${case1}" "$(dirname "$0")/../build/validate-vault.sh" >"${case1}/nested-result"; then
  printf '%s\n' 'Expected a violation for a nested templates directory' >&2
  exit 1
fi
rg -F 'public/memory/_templates/entry.md' "${case1}/nested-result"
printf '%s\n' 'validator template exemption: passed'

# Hidden Markdown in public directories is validated like any other entry:
# an unknown visibility value fails even in a dotfile, and a hidden entry in
# a flat-vault location validates normally.
hidden_case="${root}/hidden"
write_entry "${hidden_case}/notes/public/memory/.private.md" "banana" "fact"
if PRJ_ROOT="${hidden_case}" "$(dirname "$0")/../build/validate-vault.sh" >"${hidden_case}/result" 2>&1; then
  printf '%s\n' 'Expected an unknown visibility value in a hidden path to fail' >&2
  exit 1
fi
rg -F 'public/memory/.private.md: visibility: must be private, internal, or public' "${hidden_case}/result"
rm "${hidden_case}/notes/public/memory/.private.md"
write_entry "${hidden_case}/notes/public/memory/.meta/entry.md" "internal" "fact"
if ! PRJ_ROOT="${hidden_case}" "$(dirname "$0")/../build/validate-vault.sh" >"${hidden_case}/result" 2>&1; then
  cat "${hidden_case}/result" >&2
  printf '%s\n' 'Expected a hidden flat-vault entry to validate' >&2
  exit 1
fi
printf '%s\n' 'hidden public entries: passed'

# Public interfaces must not resolve symlinks into another visibility level.
link_case="${root}/links"
write_entry "${link_case}/notes/private/memory/secret.md" "private" "fact"
mkdir -p "${link_case}/notes/public/memory" "${link_case}/notes/public/_templates"
ln -s "${link_case}/notes/private/memory/secret.md" "${link_case}/notes/public/memory/link.md"
ln -s "${link_case}/notes/private/memory" "${link_case}/notes/public/memory/linked-dir"
ln -s "${link_case}/notes/private/memory/secret.md" "${link_case}/notes/public/_templates/link.md"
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
mkdir -p "${case2}/notes/internal/memory/facts"
write_entry "${case2}/notes/internal/memory/facts/matching.md" "internal" "fact"
sed -i 's/id: fact-test-entry/id: fact-example--legacy/' "${case2}/notes/internal/memory/facts/matching.md"
PRJ_ROOT="${case2}" "$(dirname "$0")/../build/validate-vault.sh" >/dev/null
python3 - "${case2}/notes/internal/memory/facts/matching.md" <<'PY'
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

# 3. public entry in internal/ is accepted: folders are organization (§2.1)
case3="${root}/case3"
mkdir -p "${case3}/notes/internal/memory/facts"
write_entry "${case3}/notes/internal/memory/facts/public-in-internal.md" "public" "fact"
if ! PRJ_ROOT="${case3}" "$(dirname "$0")/../build/validate-vault.sh" >"${case3}/result" 2>&1; then
  cat "${case3}/result" >&2
  printf '%s\n' 'Expected a public entry in internal/ to validate' >&2
  exit 1
fi
printf '%s\n' 'public entry in internal: accepted (flat vault): passed'

# 4. internal entry in public/ is accepted by the validator; projections
#    (M2) select by flag, so the flag — not the folder — decides exposure.
case4="${root}/case4"
mkdir -p "${case4}/notes/public/memory/facts"
write_entry "${case4}/notes/public/memory/facts/internal-in-public.md" "internal" "fact"
if ! PRJ_ROOT="${case4}" "$(dirname "$0")/../build/validate-vault.sh" >"${case4}/result" 2>&1; then
  cat "${case4}/result" >&2
  printf '%s\n' 'Expected an internal entry in public/ to validate' >&2
  exit 1
fi
printf '%s\n' 'internal entry in public: accepted (flat vault): passed'

# 5. private entry in internal/ is accepted: folders are organization (§2.1)
case5="${root}/case5"
mkdir -p "${case5}/notes/internal/memory/facts"
write_entry "${case5}/notes/internal/memory/facts/private-in-internal.md" "private" "fact"
if ! PRJ_ROOT="${case5}" "$(dirname "$0")/../build/validate-vault.sh" >"${case5}/result" 2>&1; then
  cat "${case5}/result" >&2
  printf '%s\n' 'Expected a private entry in internal/ to validate' >&2
  exit 1
fi
printf '%s\n' 'private entry in internal: accepted (flat vault): passed'

# 6. an entry directly under notes/ is a valid flat-vault location
case6="${root}/case6"
mkdir -p "${case6}/notes"
cat >"${case6}/notes/stray.md" <<EOF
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
if ! PRJ_ROOT="${case6}" "$(dirname "$0")/../build/validate-vault.sh" >"${case6}/result" 2>&1; then
  cat "${case6}/result" >&2
  printf '%s\n' 'Expected an entry at notes/ root to validate' >&2
  exit 1
fi
printf '%s\n' 'entry at notes/ root: accepted (flat vault): passed'

# Unknown visibility values fail closed: validation error, even in a
# flat-vault location that placement no longer judges.
unknown_visibility="${root}/unknown-visibility-value"
mkdir -p "${unknown_visibility}/notes/projects/example"
write_entry "${unknown_visibility}/notes/projects/example/banana.md" "banana" "fact"
if PRJ_ROOT="${unknown_visibility}" "$(dirname "$0")/../build/validate-vault.sh" >"${unknown_visibility}/result" 2>&1; then
  printf '%s\n' 'Expected an unknown visibility value to fail validation' >&2
  exit 1
fi
rg -F 'banana.md' "${unknown_visibility}/result" >/dev/null
rg -F 'visibility: must be private, internal, or public' "${unknown_visibility}/result" >/dev/null
printf '%s\n' 'unknown visibility value: rejected: passed'

# An entry with no visibility field is valid and defaults to private.
absent_visibility="${root}/absent-visibility"
mkdir -p "${absent_visibility}/notes/projects/example"
cat >"${absent_visibility}/notes/projects/example/default-private.md" <<EOF
---
id: fact-default-private
type: fact
title: Default Private
created: 2026-11-28
modified: 2026-11-28
author: manual
source_tool: manual
lifecycle: active
tags: [test]
---
EOF
if ! PRJ_ROOT="${absent_visibility}" "$(dirname "$0")/../build/validate-vault.sh" >"${absent_visibility}/result" 2>&1; then
  cat "${absent_visibility}/result" >&2
  printf '%s\n' 'Expected an entry without a visibility field to validate' >&2
  exit 1
fi
printf '%s\n' 'absent visibility defaults to private: passed'

dangling_skills="${root}/dangling-private-skills"
mkdir -p "${dangling_skills}/notes/private"
ln -s missing-target "${dangling_skills}/notes/private/skills"
if PRJ_ROOT="${dangling_skills}" "$(dirname "$0")/../build/validate-vault.sh" >"${dangling_skills}/result"; then
  printf '%s\n' 'Expected a dangling private skills symlink to fail' >&2
  exit 1
fi
rg -F 'private/skills: skills path must be a real directory' "${dangling_skills}/result" >/dev/null
printf '%s\n' 'dangling private skills symlink rejection: passed'

# 7. entry directly under a visibility dir is accepted (no type-area rule)
case7="${root}/case7"
mkdir -p "${case7}/notes/internal"
write_entry "${case7}/notes/internal/no-type-dir.md" "internal" "fact"
if ! PRJ_ROOT="${case7}" "$(dirname "$0")/../build/validate-vault.sh" >"${case7}/result" 2>&1; then
  cat "${case7}/result" >&2
  printf '%s\n' 'Expected an entry directly under internal/ to validate' >&2
  exit 1
fi
printf '%s\n' 'entry directly under visibility dir: accepted: passed'

# 8. an explicitly selected external vault is validated instead of the sample vault
case8="${root}/case8"
mkdir -p "${case8}/notes/public" "${case8}/external.vault/public/memory"
printf 'invalid external entry\n' >"${case8}/external.vault/public/memory/invalid.md"
if PRJ_ROOT="${case8}" APP_VAULT_ROOT="${case8}/external.vault" "$(dirname "$0")/../build/validate-vault.sh" >"${case8}/result"; then
  printf '%s\n' 'Expected a violation in the selected external vault' >&2
  exit 1
fi
rg -F 'external.vault/public/memory/invalid.md' "${case8}/result"
write_entry "${case8}/external.vault/public/memory/invalid.md" "public" "fact"
PRJ_ROOT="${case8}" APP_VAULT_ROOT="${case8}/external.vault" "$(dirname "$0")/../build/validate-vault.sh" >/dev/null
printf '%s\n' 'selected external vault: passed'

printf "default = 'external'\n[vaults.external]\npath = '%s'\n" "${case8}/external.vault" >"${root}/config.toml"
printf 'invalid external entry\n' >"${case8}/external.vault/public/memory/invalid.md"
if PRJ_ROOT="${case8}" APP_CONFIG="${root}/config.toml" "$(dirname "$0")/../build/validate-vault.sh" >"${case8}/config-result"; then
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
if PRJ_ROOT="${case8}" APP_VAULT_ROOT="${case8}/external.vault" APP_CONFIG="${root}/missing.toml" "$(dirname "$0")/../build/validate-vault.sh" >"${case8}/env-missing-result" 2>&1; then
  printf '%s\n' 'Expected a missing config to fail even with APP_VAULT_ROOT' >&2
  exit 1
fi
rg -F 'could not read the vault config' "${case8}/env-missing-result"
printf '%s\n' 'configured external vault: passed'

case9="${root}/case9"
mkdir -p "${case9}/notes/public/rules/rust"
write_entry "${case9}/notes/public/rules/rust/example.md" "public" "rule"
python3 - "${case9}/notes/public/rules/rust/example.md" <<'PY'
import sys
from pathlib import Path
path = Path(sys.argv[1])
text = path.read_text().replace('tags: [test]', 'tags: [test]\nscope: {languages: [rust], projects: [source-of-truth, example-project]}\nsummary: Prefer readable code\nalways: false\nversion: 1')
path.write_text(text)
PY
PRJ_ROOT="${case9}" "$(dirname "$0")/../build/validate-vault.sh" >/dev/null
cp "${case9}/notes/public/rules/rust/example.md" "${case9}/valid-rule"
for invalid_scope in 'scope:' 'scope: {garbage}' 'scope: {languages: rust}' 'scope: {unknown: [rust]}' 'scope: {languages: [rust],}' 'scope: {projects: source-of-truth}' 'scope: {projects: [SourceOfTruth]}'; do
  awk -v replacement="${invalid_scope}" '/^scope:/ { print replacement; next } { print }' "${case9}/valid-rule" >"${case9}/notes/public/rules/rust/example.md"
  if PRJ_ROOT="${case9}" "$(dirname "$0")/../build/validate-vault.sh" >"${case9}/result"; then
    printf 'Expected invalid scope to fail: %s\n' "${invalid_scope}" >&2
    exit 1
  fi
  rg -F 'scope: rule requires a mapping' "${case9}/result"
done
awk '/^scope:/ { print "scope:"; print "  languages:"; print "    - rust"; print "    - nix"; print "  paths: [controller/engine/*]"; next } { print }' "${case9}/valid-rule" >"${case9}/notes/public/rules/rust/example.md"
PRJ_ROOT="${case9}" "$(dirname "$0")/../build/validate-vault.sh" >/dev/null
awk '/^scope:/ { print "scope:"; print "  languages: rust"; next } { print }' "${case9}/valid-rule" >"${case9}/notes/public/rules/rust/example.md"
if PRJ_ROOT="${case9}" "$(dirname "$0")/../build/validate-vault.sh" >"${case9}/result"; then
  printf '%s\n' 'Expected non-list nested scope to fail' >&2
  exit 1
fi
rg -F 'scope: rule requires a mapping' "${case9}/result"
awk '/^scope:/ { print; print "enforced_by: clippy"; next } { print }' "${case9}/valid-rule" >"${case9}/notes/public/rules/rust/example.md"
if PRJ_ROOT="${case9}" "$(dirname "$0")/../build/validate-vault.sh" >"${case9}/result"; then
  printf '%s\n' 'Expected non-list enforced_by to fail' >&2
  exit 1
fi
rg -F 'enforced_by: must be a list of tool names' "${case9}/result"
cp "${case9}/valid-rule" "${case9}/notes/public/rules/rust/example.md"
sed -i '/^summary:/d' "${case9}/notes/public/rules/rust/example.md"
if PRJ_ROOT="${case9}" "$(dirname "$0")/../build/validate-vault.sh" >"${case9}/result"; then
  printf '%s\n' 'Expected a missing rule summary violation' >&2
  exit 1
fi
rg -F 'summary: rule requires a non-empty single-line summary' "${case9}/result"
# Restore the valid rule, then relocate it: the flat vault accepts a rule
# anywhere, and the file itself must still satisfy rule field validation.
cp "${case9}/valid-rule" "${case9}/notes/public/rules/rust/example.md"
mkdir -p "${case9}/notes/public/memory"
mv "${case9}/notes/public/rules/rust/example.md" "${case9}/notes/public/memory/example.md"
if ! PRJ_ROOT="${case9}" "$(dirname "$0")/../build/validate-vault.sh" >"${case9}/result" 2>&1; then
  cat "${case9}/result" >&2
  printf '%s\n' 'Expected a rule outside rules/ to validate (flat vault)' >&2
  exit 1
fi
printf '%s\n' 'rule outside rules/ directory: accepted: passed'

case10="${root}/case10"
write_entry "${case10}/notes/internal/memory/secret.md" "internal" "fact"
printf '%s%s\n' 'ghp_' 'ABCDEFGHIJKLMNOPQRSTUVWX' >>"${case10}/notes/internal/memory/secret.md"
if PRJ_ROOT="${case10}" "$(dirname "$0")/../build/validate-vault.sh" >"${case10}/result"; then
  printf '%s\n' 'Expected a potential secret violation' >&2
  exit 1
fi
rg -F 'secrets: possible private key or provider token' "${case10}/result"

# Skill metadata and private companion references are validated using a synthetic vault.
skill_case="${root}/skills"
write_skill "${skill_case}/notes/private/skills/private-companion.md" private skill-private-companion
write_skill "${skill_case}/notes/public/skills/public-skill.md" public skill-public-example skill-private-companion
PRJ_ROOT="${skill_case}" "$(dirname "$0")/../build/validate-vault.sh" >/dev/null
printf '%s\n' 'valid private skill companion: passed'

private_body='This synthetic private companion body is deliberately substantial enough to exercise the exact full-body disclosure check.
It spans two lines so the validator tests internal newlines as well as line-ending normalization.'
write_skill "${skill_case}/notes/private/skills/private-companion.md" private skill-private-companion "" "${private_body}"
write_skill "${skill_case}/notes/public/skills/public-skill.md" public skill-public-example skill-private-companion "Public instructions. ${private_body} Additional public instructions."
if PRJ_ROOT="${skill_case}" "$(dirname "$0")/../build/validate-vault.sh" >"${skill_case}/result"; then
  printf '%s\n' 'Expected an exact private companion body in a public skill to fail' >&2
  exit 1
fi
rg -F 'public/skills/public-skill.md: companion: body contains a full private companion body' "${skill_case}/result" >/dev/null
if python3 - "${skill_case}/result" "${private_body}" <<'PY'
from pathlib import Path
import sys

raise SystemExit(int(sys.argv[2].encode() not in Path(sys.argv[1]).read_bytes()))
PY
then
  printf '%s\n' 'Validator output must not include private companion text' >&2
  exit 1
fi
printf '%s\n' 'exact private companion body disclosure: passed'

write_skill "${skill_case}/notes/public/skills/public-skill.md" public skill-public-example skill-private-companion "Public instructions. This synthetic private companion body is deliberately substantial enough to exercise an exact full-body disclosure check. Additional public instructions."
PRJ_ROOT="${skill_case}" "$(dirname "$0")/../build/validate-vault.sh" >/dev/null
printf '%s\n' 'near-match companion body: passed'

excerpt_skill_case="${root}/private-companion-excerpt"
private_excerpt=$(python3 -c 'import sys; print(sys.argv[1].encode()[12:172].decode())' "${private_body}")
excerpt_prefix=$(python3 -c 'print("P" * 8188)')
write_skill "${excerpt_skill_case}/notes/private/skills/private-companion.md" private skill-private-companion "" "${private_body}"
write_skill "${excerpt_skill_case}/notes/public/skills/public-skill.md" public skill-public-example skill-private-companion "${excerpt_prefix}${private_excerpt}"
if PRJ_ROOT="${excerpt_skill_case}" "$(dirname "$0")/../build/validate-vault.sh" >"${excerpt_skill_case}/result"; then
  printf '%s\n' 'Expected an exact private companion excerpt across a scan chunk to fail' >&2
  exit 1
fi
rg -F 'public/skills/public-skill.md: companion: possible exact private companion excerpt of at least 160 bytes; owner review required' \
  "${excerpt_skill_case}/result" >/dev/null
if python3 - "${excerpt_skill_case}/result" "${private_excerpt}" <<'PY'
from pathlib import Path
import sys

raise SystemExit(int(sys.argv[2].encode() not in Path(sys.argv[1]).read_bytes()))
PY
then
  printf '%s\n' 'Excerpt validator output must not include private text' >&2
  exit 1
fi
printf '%s\n' 'private companion excerpt across scan chunk: passed'

short_excerpt_case="${root}/short-private-companion-excerpt"
short_excerpt=$(python3 -c 'import sys; print(sys.argv[1].encode()[:159].decode())' "${private_body}")
write_skill "${short_excerpt_case}/notes/private/skills/private-companion.md" private skill-private-companion "" "${private_body}"
write_skill "${short_excerpt_case}/notes/public/skills/public-skill.md" public skill-public-example skill-private-companion "${short_excerpt}"
PRJ_ROOT="${short_excerpt_case}" "$(dirname "$0")/../build/validate-vault.sh" >/dev/null
printf '%s\n' 'short companion excerpt below threshold: passed'

chunk_skill_case="${root}/chunked-skill-body"
chunk_prefix=$(python3 -c 'import sys; print("P" * (8192 - len(sys.argv[1].encode()) // 2))' "${private_body}")
write_skill "${chunk_skill_case}/notes/private/skills/private-companion.md" private skill-private-companion "" "${private_body}"
write_skill "${chunk_skill_case}/notes/public/skills/public-skill.md" public skill-public-example skill-private-companion "${chunk_prefix}${private_body}"
if PRJ_ROOT="${chunk_skill_case}" "$(dirname "$0")/../build/validate-vault.sh" >"${chunk_skill_case}/result"; then
  printf '%s\n' 'Expected a private body spanning a scan chunk to fail' >&2
  exit 1
fi
rg -F 'public/skills/public-skill.md: companion: body contains a full private companion body' "${chunk_skill_case}/result" >/dev/null
if python3 - "${chunk_skill_case}/result" "${private_body}" <<'PY'
from pathlib import Path
import sys

raise SystemExit(int(sys.argv[2].encode() not in Path(sys.argv[1]).read_bytes()))
PY
then
  printf '%s\n' 'Chunked match output must not include private companion text' >&2
  exit 1
fi
printf '%s\n' 'companion body across scan chunk: passed'

crlf_skill_case="${root}/crlf-skill-body"
write_skill "${crlf_skill_case}/notes/private/skills/private-companion.md" private skill-private-companion "" "${private_body}"
python3 - "${crlf_skill_case}/notes/private/skills/private-companion.md" <<'PY'
from pathlib import Path
import sys

path = Path(sys.argv[1])
path.write_bytes(path.read_bytes().replace(b"\n", b"\r\n"))
PY
write_skill "${crlf_skill_case}/notes/public/skills/public-skill.md" public skill-public-example skill-private-companion "${private_body}"
if PRJ_ROOT="${crlf_skill_case}" "$(dirname "$0")/../build/validate-vault.sh" >"${crlf_skill_case}/result"; then
  printf '%s\n' 'Expected a line-ending-normalized private body match to fail' >&2
  exit 1
fi
rg -F 'public/skills/public-skill.md: companion: body contains a full private companion body' "${crlf_skill_case}/result" >/dev/null
printf '%s\n' 'companion body line-ending normalization: passed'

oversized_skill_case="${root}/oversized-skill-body"
oversized_body=$(python3 -c 'print("x" * 65_530 + "OVERSIZE-CANARY")')
write_skill "${oversized_skill_case}/notes/private/skills/private-companion.md" private skill-private-companion "" "${oversized_body}"
write_skill "${oversized_skill_case}/notes/public/skills/public-skill.md" public skill-public-only skill-private-companion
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
write_skill "${public_only_skill_case}/notes/public/skills/public-skill.md" public skill-public-only skill-private-companion
PRJ_ROOT="${public_only_skill_case}" "$(dirname "$0")/../build/validate-vault.sh" >/dev/null
printf '%s\n' 'unresolved companion in public-only vault: passed'

skill_scalar_case="${root}/skill-scalars"
write_skill "${skill_scalar_case}/notes/public/skills/inline-null.md" public skill-inline-null
set_skill_list "${skill_scalar_case}/notes/public/skills/inline-null.md" tools null inline
write_skill "${skill_scalar_case}/notes/public/skills/inline-true.md" public skill-inline-true
set_skill_list "${skill_scalar_case}/notes/public/skills/inline-true.md" agents true inline
write_skill "${skill_scalar_case}/notes/public/skills/inline-number.md" public skill-inline-number
set_skill_list "${skill_scalar_case}/notes/public/skills/inline-number.md" secrets 17 inline
write_skill "${skill_scalar_case}/notes/public/skills/block-null.md" public skill-block-null
set_skill_list "${skill_scalar_case}/notes/public/skills/block-null.md" tools null block
write_skill "${skill_scalar_case}/notes/public/skills/block-true.md" public skill-block-true
set_skill_list "${skill_scalar_case}/notes/public/skills/block-true.md" agents true block
write_skill "${skill_scalar_case}/notes/public/skills/block-number.md" public skill-block-number
set_skill_list "${skill_scalar_case}/notes/public/skills/block-number.md" secrets 17 block
write_skill "${skill_scalar_case}/notes/public/skills/quoted-scalars.md" public skill-quoted-scalars
set_skill_list "${skill_scalar_case}/notes/public/skills/quoted-scalars.md" tools '"null", '\''true'\'', "17"' inline
write_skill "${skill_scalar_case}/notes/public/skills/quoted-comma-inline.md" public skill-quoted-comma-inline
set_skill_list "${skill_scalar_case}/notes/public/skills/quoted-comma-inline.md" tools '"browser, shell", "another, tool"' inline
write_skill "${skill_scalar_case}/notes/public/skills/quoted-block-scalars.md" public skill-quoted-block-scalars
set_skill_list "${skill_scalar_case}/notes/public/skills/quoted-block-scalars.md" tools '"null"' block
set_skill_list "${skill_scalar_case}/notes/public/skills/quoted-block-scalars.md" agents "'true'" block
set_skill_list "${skill_scalar_case}/notes/public/skills/quoted-block-scalars.md" secrets '"17"' block
write_skill "${skill_scalar_case}/notes/public/skills/quoted-comma-block.md" public skill-quoted-comma-block
set_skill_list "${skill_scalar_case}/notes/public/skills/quoted-comma-block.md" tools '"browser, shell"' block
write_skill "${skill_scalar_case}/notes/public/skills/invalid-double-hyphen.md" public skill-example--legacy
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

write_skill "${skill_case}/notes/internal/skills/internal-companion.md" internal skill-internal-companion
write_skill "${skill_case}/notes/public/skills/wrong-visibility.md" public skill-wrong-visibility skill-internal-companion
if PRJ_ROOT="${skill_case}" "$(dirname "$0")/../build/validate-vault.sh" >"${skill_case}/result"; then
  printf '%s\n' 'Expected a non-private companion to fail' >&2
  exit 1
fi
rg -F 'companion: skill-internal-companion must identify a private skill' "${skill_case}/result"
rm "${skill_case}/notes/public/skills/wrong-visibility.md"

write_skill "${skill_case}/notes/public/skills/invalid-name.md" public skill-invalid-name 'person@example.com'
if PRJ_ROOT="${skill_case}" "$(dirname "$0")/../build/validate-vault.sh" >"${skill_case}/result"; then
  printf '%s\n' 'Expected a sensitive companion value to fail its ID shape' >&2
  exit 1
fi
rg -F 'companion: must be the ID of a private skill' "${skill_case}/result"
rm "${skill_case}/notes/public/skills/invalid-name.md"

sed -i '/^description:/d; /^tools:/d; /^status:/d' "${skill_case}/notes/public/skills/public-skill.md"
if PRJ_ROOT="${skill_case}" "$(dirname "$0")/../build/validate-vault.sh" >"${skill_case}/result"; then
  printf '%s\n' 'Expected missing skill fields to fail' >&2
  exit 1
fi
rg -F 'description: skill requires a non-empty single-line description' "${skill_case}/result"
rg -F 'tools: skill requires a string list' "${skill_case}/result"
rg -F 'status: must be draft, active, or deprecated' "${skill_case}/result"

# A skill entry outside skills/ validates in a clean flat-vault fixture
# (the skill_case vault above is intentionally dirty from earlier sub-tests).
flat_skill="${root}/flat-skill"
write_skill "${flat_skill}/notes/private/memory/flat-skill.md" private skill-flat-skill
if ! PRJ_ROOT="${flat_skill}" "$(dirname "$0")/../build/validate-vault.sh" >"${flat_skill}/result" 2>&1; then
  cat "${flat_skill}/result" >&2
  printf '%s\n' 'Expected a skill entry outside skills/ to validate (flat vault)' >&2
  exit 1
fi
printf '%s\n' 'skill outside skills/ directory: accepted: passed'

printf '%s\n' 'all flat-vault visibility tests passed'

bundle_case="${root}/skill-bundles"
mkdir -p "${bundle_case}/notes/public/skills"
: >"${bundle_case}/notes/public/skills/.gitkeep"
write_skill "${bundle_case}/notes/public/skills/legacy.md" public skill-legacy
write_bundle "${bundle_case}" public review-workflow
mkdir -p "${bundle_case}/notes/public/skills/review-workflow/references" \
  "${bundle_case}/notes/public/skills/review-workflow/scripts" \
  "${bundle_case}/notes/public/skills/review-workflow/assets"
printf '%s\n' 'This Markdown sidecar is documentation, not a separate vault entry.' \
  >"${bundle_case}/notes/public/skills/review-workflow/references/guide.md"
printf '%s\n' '#!/bin/sh' 'exit 0' >"${bundle_case}/notes/public/skills/review-workflow/scripts/check.sh"
printf '%s\n' 'synthetic asset' >"${bundle_case}/notes/public/skills/review-workflow/assets/sample.txt"
PRJ_ROOT="${bundle_case}" "$(dirname "$0")/../build/validate-vault.sh" >"${bundle_case}/valid-result"
rg -F 'vault: 2 entries valid' "${bundle_case}/valid-result" >/dev/null
printf '%s\n' 'legacy and sidecar skill bundle validation: passed'

gitkeep_invalid="${root}/nonempty-skills-gitkeep"
mkdir -p "${gitkeep_invalid}/notes/internal/skills"
printf '%s\n' 'not a placeholder' >"${gitkeep_invalid}/notes/internal/skills/.gitkeep"
if PRJ_ROOT="${gitkeep_invalid}" "$(dirname "$0")/../build/validate-vault.sh" >"${gitkeep_invalid}/result"; then
  printf '%s\n' 'Expected a nonempty skills .gitkeep to fail' >&2
  exit 1
fi
rg -F 'internal/skills/.gitkeep: expected a skill bundle directory' "${gitkeep_invalid}/result" >/dev/null
printf '%s\n' 'nonempty skills .gitkeep rejection: passed'

bundle_optional="${root}/bundle-optional-metadata"
write_bundle "${bundle_optional}" public optional-fields
python3 - "${bundle_optional}/notes/public/skills/optional-fields/SKILL.md" <<'PY'
import json
from pathlib import Path
import sys

path = Path(sys.argv[1])
lines = path.read_text(encoding="utf-8").splitlines()
for index, line in enumerate(lines):
    if line.startswith("  sot: '"):
        record = json.loads(line[len("  sot: '"):-1])
        record.update({
            "supersedes": ["skill-older"],
            "superseded_by": "skill-newer",
            "expires": "2027-12-03",
            "confidence": 0.75,
            "published": [{
                "target": "example",
                "url": "https://example.invalid/skill",
                "published_at": "2026-12-03T00:00:00Z",
                "source_version": "0" * 40,
            }],
        })
        lines[index] = "  sot: '" + json.dumps(record, sort_keys=True, separators=(",", ":")) + "'"
        break
else:
    raise SystemExit("missing metadata in test fixture")
path.write_text("\n".join(lines) + "\n", encoding="utf-8")
PY
PRJ_ROOT="${bundle_optional}" "$(dirname "$0")/../build/validate-vault.sh" >"${bundle_optional}/result"
rg -F 'vault: 1 entries valid' "${bundle_optional}/result" >/dev/null
printf '%s\n' 'supported optional bundle fields: passed'

invalid_index=0
for invalid_record in \
  '"published":[{"target":"example","url":"relative/path","published_at":"2026-12-03T00:00:00Z","source_version":"0000000000000000000000000000000000000000"}]' \
  '"published":[{"target":"example","url":"https://example.invalid/skill","published_at":"2026-02-30T00:00:00Z","source_version":"0000000000000000000000000000000000000000"}]' \
  '"supersedes":["bad id"]' \
  '"superseded_by":"bad id"'; do
  invalid_index=$((invalid_index + 1))
  invalid_optional="${root}/invalid-optional-${invalid_index}"
  write_bundle "${invalid_optional}" public optional-fields
  set_bundle_sot_fields "${invalid_optional}/notes/public/skills/optional-fields/SKILL.md" "{${invalid_record}}"
  if PRJ_ROOT="${invalid_optional}" "$(dirname "$0")/../build/validate-vault.sh" >"${invalid_optional}/result"; then
    printf '%s\n' 'Expected an invalid optional bundle value to fail' >&2
    exit 1
  fi
  case ${invalid_index} in
  1 | 2) expected='metadata.sot published must contain complete publication records' ;;
  3) expected='metadata.sot supersedes must contain valid entry IDs' ;;
  4) expected='metadata.sot superseded_by must be a valid entry ID' ;;
  *) exit 1 ;;
  esac
  rg -F "${expected}" "${invalid_optional}/result" >/dev/null
done
printf '%s\n' 'invalid publication and supersession metadata rejection: passed'

bundle_companion="${root}/bundle-private-companion-sidecar"
write_skill "${bundle_companion}/notes/private/skills/private-companion.md" private skill-private-companion "" "${private_body}"
write_bundle "${bundle_companion}" public public-bundle skill-private-companion
mkdir -p "${bundle_companion}/notes/public/skills/public-bundle/references"
printf '%s\n' "${private_body}" >"${bundle_companion}/notes/public/skills/public-bundle/references/guide.md"
if PRJ_ROOT="${bundle_companion}" "$(dirname "$0")/../build/validate-vault.sh" >"${bundle_companion}/result"; then
  printf '%s\n' 'Expected a private companion body in a public bundle sidecar to fail' >&2
  exit 1
fi
rg -F 'public/skills/public-bundle/SKILL.md: companion: body contains a full private companion body' \
  "${bundle_companion}/result" >/dev/null
if python3 - "${bundle_companion}/result" "${private_body}" <<'PY'
from pathlib import Path
import sys

raise SystemExit(int(sys.argv[2].encode() not in Path(sys.argv[1]).read_bytes()))
PY
then
  printf '%s\n' 'Bundle companion output must not contain private body text' >&2
  exit 1
fi
printf '%s\n' 'private companion body in bundle sidecar rejection: passed'

bundle_companion_excerpt="${root}/bundle-private-companion-sidecar-excerpt"
write_skill "${bundle_companion_excerpt}/notes/private/skills/private-companion.md" private skill-private-companion "" "${private_body}"
write_bundle "${bundle_companion_excerpt}" public public-bundle skill-private-companion
mkdir -p "${bundle_companion_excerpt}/notes/public/skills/public-bundle/references"
printf '%s\n' "Public guide begins. ${private_excerpt} Public guide ends." \
  >"${bundle_companion_excerpt}/notes/public/skills/public-bundle/references/guide.md"
if PRJ_ROOT="${bundle_companion_excerpt}" "$(dirname "$0")/../build/validate-vault.sh" \
  >"${bundle_companion_excerpt}/result"; then
  printf '%s\n' 'Expected a private companion excerpt in a public bundle sidecar to require review' >&2
  exit 1
fi
rg -F 'public/skills/public-bundle/SKILL.md: companion: possible exact private companion excerpt of at least 160 bytes; owner review required' \
  "${bundle_companion_excerpt}/result" >/dev/null
if python3 - "${bundle_companion_excerpt}/result" "${private_excerpt}" <<'PY'
from pathlib import Path
import sys

raise SystemExit(int(sys.argv[2].encode() not in Path(sys.argv[1]).read_bytes()))
PY
then
  printf '%s\n' 'Bundle excerpt diagnostic must not include private text' >&2
  exit 1
fi
printf '%s\n' 'private companion excerpt in bundle sidecar review: passed'

bundle_invalid="${root}/invalid-skill-bundles"
write_bundle "${bundle_invalid}" public review-workflow
sed -i 's/^name: review-workflow$/name: different-name/' \
  "${bundle_invalid}/notes/public/skills/review-workflow/SKILL.md"
if PRJ_ROOT="${bundle_invalid}" "$(dirname "$0")/../build/validate-vault.sh" >"${bundle_invalid}/name-result"; then
  printf '%s\n' 'Expected mismatched bundle name to fail' >&2
  exit 1
fi
rg -F 'SKILL.md name must match its directory' "${bundle_invalid}/name-result" >/dev/null
rm "${bundle_invalid}/notes/public/skills/review-workflow/SKILL.md"
if PRJ_ROOT="${bundle_invalid}" "$(dirname "$0")/../build/validate-vault.sh" >"${bundle_invalid}/missing-result"; then
  printf '%s\n' 'Expected missing SKILL.md to fail' >&2
  exit 1
fi
rg -F 'bundle requires one root SKILL.md' "${bundle_invalid}/missing-result" >/dev/null
write_bundle "${bundle_invalid}" public review-workflow
sed -i 's/^  sot:/  other:/' "${bundle_invalid}/notes/public/skills/review-workflow/SKILL.md"
if PRJ_ROOT="${bundle_invalid}" "$(dirname "$0")/../build/validate-vault.sh" >"${bundle_invalid}/metadata-result"; then
  printf '%s\n' 'Expected invalid metadata to fail' >&2
  exit 1
fi
rg -F 'metadata must contain only the sot field' "${bundle_invalid}/metadata-result" >/dev/null
printf '%s\n' 'bundle frontmatter rejection cases: passed'

bundle_collision="${root}/bundle-name-collision"
write_skill "${bundle_collision}/notes/public/skills/review-workflow.md" public skill-review-workflow
write_bundle "${bundle_collision}" public review-workflow
if PRJ_ROOT="${bundle_collision}" "$(dirname "$0")/../build/validate-vault.sh" >"${bundle_collision}/result"; then
  printf '%s\n' 'Expected a bundle and standalone name collision to fail' >&2
  exit 1
fi
rg -F 'name collides with a standalone skill' "${bundle_collision}/result" >/dev/null
printf '%s\n' 'bundle name collision: passed'

bundle_link="${root}/bundle-symlink"
write_bundle "${bundle_link}" public safe-bundle
ln -s /etc/passwd "${bundle_link}/notes/public/skills/safe-bundle/references-link"
if PRJ_ROOT="${bundle_link}" "$(dirname "$0")/../build/validate-vault.sh" >"${bundle_link}/result"; then
  printf '%s\n' 'Expected a bundle symlink to fail' >&2
  exit 1
fi
rg -F 'bundle contains a symlink' "${bundle_link}/result" >/dev/null
printf '%s\n' 'bundle symlink rejection: passed'

bundle_unsafe="${root}/bundle-unsafe-path"
write_bundle "${bundle_unsafe}" public safe-bundle
mkdir "${bundle_unsafe}/notes/public/skills/safe-bundle/%2e%2e"
if PRJ_ROOT="${bundle_unsafe}" "$(dirname "$0")/../build/validate-vault.sh" >"${bundle_unsafe}/result"; then
  printf '%s\n' 'Expected an encoded dot-segment path to fail' >&2
  exit 1
fi
rg -F 'encoded separator or dot segment' "${bundle_unsafe}/result" >/dev/null
printf '%s\n' 'bundle encoded traversal rejection: passed'

bundle_control="${root}/bundle-control-path"
write_bundle "${bundle_control}" public safe-bundle
printf '%s' 'invalid path' >"${bundle_control}/notes/public/skills/safe-bundle/$(printf 'bad\nname')"
if PRJ_ROOT="${bundle_control}" "$(dirname "$0")/../build/validate-vault.sh" >"${bundle_control}/result"; then
  printf '%s\n' 'Expected a control character in a bundle path to fail' >&2
  exit 1
fi
rg -F 'bundle path contains an unsafe component' "${bundle_control}/result" >/dev/null
printf '%s\n' 'bundle control path rejection: passed'

bundle_unicode_control="${root}/bundle-unicode-control"
write_bundle "${bundle_unicode_control}" public safe-bundle
python3 - "${bundle_unicode_control}/notes/public/skills/safe-bundle" <<'PY'
from pathlib import Path
import sys

(Path(sys.argv[1]) / "unsafe\u202e-name").write_text("synthetic", encoding="utf-8")
PY
if PRJ_ROOT="${bundle_unicode_control}" "$(dirname "$0")/../build/validate-vault.sh" >"${bundle_unicode_control}/result"; then
  printf '%s\n' 'Expected a Unicode format control in a bundle path to fail' >&2
  exit 1
fi
rg -F 'bundle path contains an unsafe component' "${bundle_unicode_control}/result" >/dev/null
printf '%s\n' 'bundle Unicode control path rejection: passed'

bundle_duplicate="${root}/bundle-duplicate-path"
write_bundle "${bundle_duplicate}" public safe-bundle
printf '%s\n' 'first' >"${bundle_duplicate}/notes/public/skills/safe-bundle/asset"
printf '%s\n' 'second' >"${bundle_duplicate}/notes/public/skills/safe-bundle/%61sset"
if PRJ_ROOT="${bundle_duplicate}" "$(dirname "$0")/../build/validate-vault.sh" >"${bundle_duplicate}/result"; then
  printf '%s\n' 'Expected a noncanonical encoded bundle path to fail' >&2
  exit 1
fi
rg -F 'not canonical NFC text without percent escapes' "${bundle_duplicate}/result" >/dev/null
printf '%s\n' 'bundle noncanonical encoded path rejection: passed'

bundle_nested_collision="${root}/bundle-nested-collision"
write_bundle "${bundle_nested_collision}" public safe-bundle
mkdir -p "${bundle_nested_collision}/notes/public/skills/safe-bundle/references" \
  "${bundle_nested_collision}/notes/public/skills/safe-bundle/%72eferences"
printf '%s\n' 'first' >"${bundle_nested_collision}/notes/public/skills/safe-bundle/references/guide.md"
printf '%s\n' 'second' >"${bundle_nested_collision}/notes/public/skills/safe-bundle/%72eferences/guide.md"
if PRJ_ROOT="${bundle_nested_collision}" "$(dirname "$0")/../build/validate-vault.sh" >"${bundle_nested_collision}/result"; then
  printf '%s\n' 'Expected a nested encoded path collision to fail' >&2
  exit 1
fi
rg -F 'not canonical NFC text without percent escapes' "${bundle_nested_collision}/result" >/dev/null
printf '%s\n' 'nested normalized path collision rejection: passed'

bundle_unicode_collision="${root}/bundle-unicode-collision"
write_bundle "${bundle_unicode_collision}" public safe-bundle
python3 - "${bundle_unicode_collision}/notes/public/skills/safe-bundle" <<'PY'
from pathlib import Path
import sys

root = Path(sys.argv[1])
for name in ("café", "cafe\u0301"):
    directory = root / "references" / name
    directory.mkdir(parents=True)
    (directory / "guide.md").write_text("synthetic", encoding="utf-8")
PY
if PRJ_ROOT="${bundle_unicode_collision}" "$(dirname "$0")/../build/validate-vault.sh" >"${bundle_unicode_collision}/result"; then
  printf '%s\n' 'Expected a noncanonical Unicode path collision to fail' >&2
  exit 1
fi
rg -F 'not canonical NFC text without percent escapes' "${bundle_unicode_collision}/result" >/dev/null
printf '%s\n' 'nested Unicode normalization collision rejection: passed'

bundle_race="${root}/bundle-open-race"
write_bundle "${bundle_race}" public safe-bundle
printf '%s\n' 'regular before race' >"${bundle_race}/notes/public/skills/safe-bundle/race"
if ! timeout 5 python3 - "$(dirname "$0")/../build/validate-skill-bundles.py" \
  "${bundle_race}/notes/public/skills/safe-bundle" <<'PY'
import importlib.util
import os
from pathlib import Path
import sys
import time

helper, bundle = Path(sys.argv[1]), Path(sys.argv[2])
spec = importlib.util.spec_from_file_location("bundle_validator", helper)
module = importlib.util.module_from_spec(spec)
assert spec.loader is not None
spec.loader.exec_module(module)
root_fd = os.open(bundle, os.O_RDONLY | os.O_DIRECTORY)
real_stat = os.stat
swapped = False

def swap_after_stat(path, *args, **kwargs):
    global swapped
    result = real_stat(path, *args, **kwargs)
    if path == "race" and not swapped:
        os.unlink(path, dir_fd=kwargs["dir_fd"])
        os.mkfifo(path, dir_fd=kwargs["dir_fd"])
        swapped = True
    return result

try:
    os.stat = swap_after_stat
    try:
        module.list_bundle(root_fd, time.monotonic())
    except module.BundleError:
        if not swapped:
            raise
    else:
        raise SystemExit("race replacement was not rejected")
finally:
    os.stat = real_stat
    os.close(root_fd)
PY
then
  printf '%s\n' 'Expected a regular-file to FIFO race to fail safely without blocking' >&2
  exit 1
fi
printf '%s\n' 'bundle nonblocking open race rejection: passed'

bundle_depth="${root}/bundle-path-depth"
write_bundle "${bundle_depth}" public safe-bundle
deep_path="${bundle_depth}/notes/public/skills/safe-bundle"
for index in $(seq 1 16); do
  deep_path="${deep_path}/d${index}"
  mkdir "${deep_path}"
done
printf '%s\n' 'leaf' >"${deep_path}/leaf.txt"
if PRJ_ROOT="${bundle_depth}" "$(dirname "$0")/../build/validate-vault.sh" >"${bundle_depth}/result"; then
  printf '%s\n' 'Expected bundle path depth over 16 components to fail' >&2
  exit 1
fi
rg -F 'bundle path exceeds the 16-component limit' "${bundle_depth}/result" >/dev/null
printf '%s\n' 'bundle path depth limit: passed'

bundle_special="${root}/bundle-special-file"
write_bundle "${bundle_special}" public safe-bundle
mkfifo "${bundle_special}/notes/public/skills/safe-bundle/pipe"
if PRJ_ROOT="${bundle_special}" "$(dirname "$0")/../build/validate-vault.sh" >"${bundle_special}/result"; then
  printf '%s\n' 'Expected a non-regular bundle file to fail' >&2
  exit 1
fi
rg -F 'bundle contains a non-regular file' "${bundle_special}/result" >/dev/null
printf '%s\n' 'bundle special file rejection: passed'

bundle_nested="${root}/bundle-nested-skill"
write_bundle "${bundle_nested}" public safe-bundle
mkdir -p "${bundle_nested}/notes/public/skills/safe-bundle/nested"
cp "${bundle_nested}/notes/public/skills/safe-bundle/SKILL.md" \
  "${bundle_nested}/notes/public/skills/safe-bundle/nested/SKILL.md"
if PRJ_ROOT="${bundle_nested}" "$(dirname "$0")/../build/validate-vault.sh" >"${bundle_nested}/result"; then
  printf '%s\n' 'Expected a nested SKILL.md to fail' >&2
  exit 1
fi
rg -F 'nested SKILL.md files are not supported' "${bundle_nested}/result" >/dev/null
printf '%s\n' 'nested skill rejection: passed'

bundle_secret="${root}/bundle-secret-sidecar"
write_bundle "${bundle_secret}" public secret-check
mkdir -p "${bundle_secret}/notes/public/skills/secret-check/references"
printf '%s\n' 'synthetic credential: ghp_ABCDEFGHIJKLMNOPQRSTUVWX' \
  >"${bundle_secret}/notes/public/skills/secret-check/references/guide.md"
if PRJ_ROOT="${bundle_secret}" "$(dirname "$0")/../build/validate-vault.sh" >"${bundle_secret}/result"; then
  printf '%s\n' 'Expected a known credential pattern in a bundle sidecar to fail' >&2
  exit 1
fi
rg -F 'references/guide.md: possible private key or provider token' "${bundle_secret}/result" >/dev/null
if rg -F 'ghp_ABCDEFGHIJKLMNOPQRSTUVWX' "${bundle_secret}/result" >/dev/null; then
  printf '%s\n' 'Bundle diagnostics must not include credential-like text' >&2
  exit 1
fi
printf '%s\n' 'bundle sidecar secret scan: passed'

bundle_limits="${root}/bundle-limits"
write_bundle "${bundle_limits}" public too-many
for index in $(seq 1 512); do
  : >"${bundle_limits}/notes/public/skills/too-many/file-${index}"
done
if PRJ_ROOT="${bundle_limits}" "$(dirname "$0")/../build/validate-vault.sh" >"${bundle_limits}/result"; then
  printf '%s\n' 'Expected more than 512 bundle files to fail' >&2
  exit 1
fi
rg -F 'bundle exceeds the 512-file limit' "${bundle_limits}/result" >/dev/null
printf '%s\n' 'bundle file count limit: passed'

bundle_bytes="${root}/bundle-bytes"
write_bundle "${bundle_bytes}" public too-large
truncate -s 16777217 "${bundle_bytes}/notes/public/skills/too-large/large.bin"
if PRJ_ROOT="${bundle_bytes}" "$(dirname "$0")/../build/validate-vault.sh" >"${bundle_bytes}/result"; then
  printf '%s\n' 'Expected more than 16 MiB bundle bytes to fail' >&2
  exit 1
fi
rg -F 'bundle exceeds the 16 MiB size limit' "${bundle_bytes}/result" >/dev/null
printf '%s\n' 'bundle size limit: passed'

# Adoption backup folders at the vault root are excluded from validation.
backup_case="${root}/backup-exclusion"
mkdir -p "${backup_case}/notes/sot-backup" "${backup_case}/notes/sot-backup-1"
printf 'invalid backup entry\n' >"${backup_case}/notes/sot-backup/note.md"
printf 'invalid backup entry\n' >"${backup_case}/notes/sot-backup-1/note.md"
PRJ_ROOT="${backup_case}" "$(dirname "$0")/../build/validate-vault.sh"
printf '%s\n' 'adoption backup exclusion: passed'
mkdir -p "${backup_case}/notes/sot-backup-project"
printf 'invalid ordinary folder\n' >"${backup_case}/notes/sot-backup-project/note.md"
if PRJ_ROOT="${backup_case}" "$(dirname "$0")/../build/validate-vault.sh" >"${backup_case}/ordinary-folder-result"; then
  printf '%s\n' 'Expected ordinary sot-backup-project directory to be validated' >&2
  exit 1
fi
rg -F 'sot-backup-project/note.md' "${backup_case}/ordinary-folder-result" >/dev/null
printf '%s\n' 'ordinary backup-like folder validation boundary: passed'
printf 'invalid entry\n' >"${backup_case}/notes/outside-backup.md"
if PRJ_ROOT="${backup_case}" "$(dirname "$0")/../build/validate-vault.sh" >"${backup_case}/result"; then
  printf '%s\n' 'Expected a violation outside the backup folders' >&2
  exit 1
fi
rg -F 'outside-backup.md' "${backup_case}/result"
printf '%s\n' 'adoption backup exclusion boundary: passed'
