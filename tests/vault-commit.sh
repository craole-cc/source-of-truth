#!/bin/sh
#DOC Exercise vault commits using an isolated temporary Git repository.
set -eu
repo=$(mktemp -d)
repo2=
trap 'rm -rf "$repo"; if [ -n "${repo2}" ]; then rm -rf "$repo2"; fi' EXIT HUP INT TERM
today=$(date +%F) || exit 1
assert_head_is() {
  current_head=$(git rev-parse HEAD) || return 1
  [ "${current_head}" = "$1" ]
}
source_dir=$(CDPATH='' cd "$(dirname "$0")/.." && pwd -P)
mkdir -p "${repo}/build" "${repo}/notes/public/memory"
cp "${source_dir}/build/validate-vault.sh" "${source_dir}/build/vault-commit.sh" \
  "${source_dir}/build/check-skill-companion-bodies.py" \
  "${source_dir}/build/validate-skill-bundles.py" "${repo}/build/"
cp "${source_dir}/.rumdl.toml" "${repo}/"
cd "${repo}"
git init -q
git config user.name 'Vault test'
git config user.email 'vault-test@example.invalid'
cat >notes/public/memory/note.md <<'NOTE'
---
id: fact-vault-test
type: fact
title: Vault test
created: 2020-01-01
modified: 2020-01-01
author: manual
source_tool: manual
visibility: public
lifecycle: draft
tags: []
---

Original.
NOTE
sed 's/fact-vault-test/fact-independent/' notes/public/memory/note.md >notes/public/memory/independent.md
printf 'before\n' >unrelated.txt
git add .
git commit -qm 'Initial test state'
printf 'changed   \n\n| Item | Value |\n| --- | --- |\n| A | B |\n' >>notes/public/memory/note.md
sed 's/fact-vault-test/fact-vault-test-new/' notes/public/memory/note.md >'notes/public/memory/Decision Test.md'
printf 'unrelated staged\n' >>unrelated.txt
git add unrelated.txt
before=$(git rev-parse HEAD)
PRJ_ROOT="${repo}" build/vault-commit.sh --dry-run >"${repo}/dry-run-output"
rg -F 'vault-commit: would reformat notes/public/memory/Decision Test.md' "${repo}/dry-run-output"
rg -q 'changed   $' 'notes/public/memory/Decision Test.md'
assert_head_is "${before}"
rg -q '^modified: 2020-01-01$' notes/public/memory/note.md
mkdir -p "${repo}/fake-bin"
cat >"${repo}/fake-bin/rumdl" <<'FAKE'
#!/bin/sh
printf '\nUnexpected content\n' >>"$4"
FAKE
chmod +x "${repo}/fake-bin/rumdl"
if PATH="${repo}/fake-bin:${PATH}" PRJ_ROOT="${repo}" build/vault-commit.sh >"${repo}/unsafe-output" 2>&1; then
  printf '%s\n' 'Expected non-whitespace formatter changes to be rejected' >&2
  exit 1
fi
rg -F 'rumdl would change content beyond whitespace or table alignment' "${repo}/unsafe-output"
assert_head_is "${before}"
rg -q 'changed   $' 'notes/public/memory/Decision Test.md'
PRJ_ROOT="${repo}" build/vault-commit.sh
git show HEAD:notes/public/memory/note.md | rg -F "modified: ${today}"
git cat-file -e 'HEAD:notes/public/memory/Decision Test.md'
git show 'HEAD:notes/public/memory/Decision Test.md' | rg -q '^changed$'
committed_unrelated=$(git show HEAD:unrelated.txt) || exit 1
[ "${committed_unrelated}" = 'before' ]
git diff --cached --quiet -- unrelated.txt && exit 1
git mv 'notes/public/memory/Decision Test.md' 'notes/public/memory/Renamed Note.md'
rm notes/public/memory/note.md
sed 's/fact-vault-test-new/fact-vault-test-untracked/' 'notes/public/memory/Renamed Note.md' >'notes/public/memory/New Note.md'
git status --porcelain=v1 -z -- notes/public >"${repo}/status-before"
before=$(git rev-parse HEAD)
for mode in --dry-run normal; do
  if [ "${mode}" = normal ]; then
    PRJ_ROOT="${repo}" build/vault-commit.sh >"${repo}/warning-output"
  else
    PRJ_ROOT="${repo}" build/vault-commit.sh "${mode}" >"${repo}/warning-output"
  fi
  rg -F 'not committed: deleted/renamed, handle manually:' "${repo}/warning-output"
  rg -Fx 're-run with --include-moves to commit these' "${repo}/warning-output"
  rg -F 'notes/public/memory/Decision Test.md' "${repo}/warning-output"
  rg -F 'notes/public/memory/Renamed Note.md' "${repo}/warning-output"
  rg -F 'notes/public/memory/note.md' "${repo}/warning-output"
  rg -F 'skipping untracked note while deletions or renames exist: notes/public/memory/New Note.md' "${repo}/warning-output"
  git status --porcelain=v1 -z -- notes/public >"${repo}/status-after"
  cmp "${repo}/status-before" "${repo}/status-after"
  assert_head_is "${before}"
done
printf '\nIndependent change.\n' >>notes/public/memory/independent.md
PRJ_ROOT="${repo}" build/vault-commit.sh >"${repo}/independent-output"
rg -F 'not committed: deleted/renamed, handle manually:' "${repo}/independent-output"
git status --porcelain=v1 -z -- notes/public >"${repo}/status-after"
cmp "${repo}/status-before" "${repo}/status-after"
git show HEAD:notes/public/memory/independent.md | rg -F 'Independent change.'
git reset --hard -q HEAD
rm 'notes/public/memory/New Note.md'
mv 'notes/public/memory/Decision Test.md' 'notes/public/memory/Unstaged Rename.md'
git status --porcelain=v1 -z -- notes/public >"${repo}/status-before"
before=$(git rev-parse HEAD)
PRJ_ROOT="${repo}" build/vault-commit.sh >"${repo}/unstaged-output"
rg -F 'notes/public/memory/Decision Test.md' "${repo}/unstaged-output"
rg -F 'skipping untracked note while deletions or renames exist: notes/public/memory/Unstaged Rename.md' "${repo}/unstaged-output"
git status --porcelain=v1 -z -- notes/public >"${repo}/status-after"
cmp "${repo}/status-before" "${repo}/status-after"
assert_head_is "${before}"
mv 'notes/public/memory/Unstaged Rename.md' 'notes/public/memory/Decision Test.md'
sed 's/^modified: .*/modified: 2001-01-01/' 'notes/public/memory/Decision Test.md' >"${repo}/old-note"
cp "${repo}/old-note" 'notes/public/memory/Decision Test.md'
git add -- 'notes/public/memory/Decision Test.md'
git commit --only -qm 'Prepare old modification date' -- 'notes/public/memory/Decision Test.md'
cp 'notes/public/memory/Decision Test.md' "${repo}/pure-rename-before"
mv 'notes/public/memory/Decision Test.md' 'notes/public/memory/UI Renamed.md'
rm notes/public/memory/note.md
sed 's/fact-independent/fact-new-opt-in/' notes/public/memory/independent.md >'notes/public/memory/New Note.md'
printf 'staged outside public\n' >>unrelated.txt
git add unrelated.txt
git status --porcelain=v1 -z -- notes/public >"${repo}/include-before"
before=$(git rev-parse HEAD)
PRJ_ROOT="${repo}" build/vault-commit.sh --include-moves --dry-run >"${repo}/include-dry"
rg -F 'notes/public/memory/Decision Test.md' "${repo}/include-dry"
rg -F 'notes/public/memory/UI Renamed.md' "${repo}/include-dry"
rg -F 'notes/public/memory/note.md' "${repo}/include-dry"
rg -F 'notes/public/memory/New Note.md' "${repo}/include-dry"
printf '%s\n' '  notes/public/memory/Decision Test.md' '  notes/public/memory/UI Renamed.md' \
  '  notes/public/memory/note.md' '  notes/public/memory/New Note.md' | sort >"${repo}/expected-paths"
awk '/^vault-commit: paths to stage:$/ { section = 1; next }
     /^vault-commit: paths to commit / { section = 0 }
     section { print }' "${repo}/include-dry" | sort >"${repo}/stage-paths"
awk '/^vault-commit: paths to commit / { section = 1; next }
     /^vault-commit: dry run/ { section = 0 }
     section { print }' "${repo}/include-dry" | sort >"${repo}/commit-paths"
cmp "${repo}/expected-paths" "${repo}/stage-paths"
cmp "${repo}/expected-paths" "${repo}/commit-paths"
git status --porcelain=v1 -z -- notes/public >"${repo}/include-after"
cmp "${repo}/include-before" "${repo}/include-after"
cmp "${repo}/pure-rename-before" 'notes/public/memory/UI Renamed.md'
assert_head_is "${before}"
PRJ_ROOT="${repo}" build/vault-commit.sh --include-moves >"${repo}/include-output"
git show --format= --name-status --find-renames HEAD
git cat-file -e 'HEAD:notes/public/memory/UI Renamed.md'
git cat-file -e 'HEAD:notes/public/memory/New Note.md'
if git cat-file -e HEAD:notes/public/memory/note.md 2>/dev/null; then exit 1; fi
cmp "${repo}/pure-rename-before" 'notes/public/memory/UI Renamed.md'
git show 'HEAD:notes/public/memory/New Note.md' | rg -F "modified: ${today}"
git diff --cached --quiet -- unrelated.txt && exit 1
git mv 'notes/public/memory/UI Renamed.md' 'notes/public/memory/Staged Rename.md'
cp 'notes/public/memory/Staged Rename.md' "${repo}/staged-rename-before"
PRJ_ROOT="${repo}" build/vault-commit.sh --dry-run --include-moves >"${repo}/staged-dry"
rg -F 'notes/public/memory/Staged Rename.md' "${repo}/staged-dry"
PRJ_ROOT="${repo}" build/vault-commit.sh --include-moves >"${repo}/staged-output"
cmp "${repo}/staged-rename-before" 'notes/public/memory/Staged Rename.md'
git cat-file -e 'HEAD:notes/public/memory/Staged Rename.md'
git mv 'notes/public/memory/Staged Rename.md' 'notes/public/memory/Changed Rename.md'
printf '\nChanged after rename.\n' >>'notes/public/memory/Changed Rename.md'
PRJ_ROOT="${repo}" build/vault-commit.sh --include-moves >"${repo}/changed-rename-output"
git show 'HEAD:notes/public/memory/Changed Rename.md' | rg -F "modified: ${today}"
git show 'HEAD:notes/public/memory/Changed Rename.md' | rg -F 'Changed after rename.'
git rm -q 'notes/public/memory/New Note.md'
PRJ_ROOT="${repo}" build/vault-commit.sh --include-moves >"${repo}/deletion-output"
if git cat-file -e 'HEAD:notes/public/memory/New Note.md' 2>/dev/null; then exit 1; fi
rg -F 'notes/public/memory/New Note.md' "${repo}/deletion-output"
mv 'notes/public/memory/Changed Rename.md' 'notes/public/memory/Invalid Move.md'
printf 'invalid\n' >'notes/public/memory/Invalid Note.md'
git status --porcelain=v1 -z -- notes/public >"${repo}/invalid-move-before"
before=$(git rev-parse HEAD)
if PRJ_ROOT="${repo}" build/vault-commit.sh --include-moves >"${repo}/invalid-move-output"; then
  printf '%s\n' 'Expected invalid note to block move commit' >&2
  exit 1
fi
rg -F 'notes/public/memory/Invalid Note.md: frontmatter:' "${repo}/invalid-move-output"
git status --porcelain=v1 -z -- notes/public >"${repo}/invalid-move-after"
cmp "${repo}/invalid-move-before" "${repo}/invalid-move-after"
assert_head_is "${before}"
rm 'notes/public/memory/Invalid Note.md'
mv 'notes/public/memory/Invalid Move.md' 'notes/public/memory/Changed Rename.md'
mkdir -p notes/private
git mv 'notes/public/memory/Changed Rename.md' 'notes/private/Outside Rename.md'
git status --porcelain=v1 -z -- content >"${repo}/cross-boundary-before"
before=$(git rev-parse HEAD)
if PRJ_ROOT="${repo}" build/vault-commit.sh --include-moves >"${repo}/cross-boundary-output" 2>&1; then
  printf '%s\n' 'Expected cross-boundary rename to be rejected' >&2
  exit 1
fi
rg -F 'vault-commit: rename crosses public boundary:' "${repo}/cross-boundary-output"
git status --porcelain=v1 -z -- content >"${repo}/cross-boundary-after"
cmp "${repo}/cross-boundary-before" "${repo}/cross-boundary-after"
assert_head_is "${before}"
git reset --hard -q HEAD
mkdir -p notes/public/_templates
printf 'unexpanded template\n' >notes/public/_templates/original.md
git add -- notes/public/_templates/original.md
git commit --only -qm 'Prepare template' -- notes/public/_templates/original.md
git mv notes/public/_templates/original.md notes/public/_templates/renamed.md
before=$(git rev-parse HEAD)
if PRJ_ROOT="${repo}" build/vault-commit.sh --include-moves >"${repo}/template-move-output" 2>&1; then
  printf '%s\n' 'Expected template move to require manual handling' >&2
  exit 1
fi
rg -F 'vault-commit: handle template moves manually' "${repo}/template-move-output"
assert_head_is "${before}"
git reset --hard -q HEAD
printf 'invalid\n' >notes/public/memory/invalid.md
mkdir -p "${repo}/external/public"
before=$(git rev-parse HEAD)
# APP_VAULT_ROOT selects the external vault nested in this Git repository;
# the invalid note in the default notes/ is outside the selected vault.
PRJ_ROOT="${repo}" APP_VAULT_ROOT="${repo}/external" build/vault-commit.sh >"${repo}/external-output"
rg -F 'vault-commit: no changed public Markdown notes' "${repo}/external-output"
assert_head_is "${before}"
mkdir -p "${repo}/external/public/memory"
printf 'invalid\n' >"${repo}/external/public/memory/invalid.md"
if PRJ_ROOT="${repo}" APP_VAULT_ROOT="${repo}/external" build/vault-commit.sh >"${repo}/invalid-output"; then
  printf '%s\n' 'Expected invalid note in selected vault to block commit' >&2
  exit 1
fi
assert_head_is "${before}"
rg -F 'external/public/memory/invalid.md: frontmatter:' "${repo}/invalid-output"
rm "${repo}/external/public/memory/invalid.md"
sed 's/fact-independent/fact-external-vault/' notes/public/memory/independent.md >"${repo}/external/public/memory/external.md"
printf '\nExternal change.\n' >>"${repo}/external/public/memory/external.md"
PRJ_ROOT="${repo}" build/vault-commit.sh --vault-root "${repo}/external" >"${repo}/external-commit-output"
git cat-file -e 'HEAD:external/public/memory/external.md'
git show 'HEAD:external/public/memory/external.md' | rg -F "modified: ${today}"
git show 'HEAD:external/public/memory/external.md' | rg -F 'External change.'
if git cat-file -e 'HEAD:notes/public/memory/invalid.md' 2>/dev/null; then exit 1; fi
rm notes/public/memory/invalid.md

# Exercise the real checkout helper's config-resolution path. The fixture's
# copied helper above intentionally has no toolchain/configuration crate.
config_file="${repo}/selected-vault.toml"
printf "default = 'external'\n[vaults.external]\npath = '%s'\n" "${repo}/external" >"${config_file}"
printf 'invalid\n' >"${repo}/external/public/memory/config-selected-invalid.md"
if env -u APP_VAULT_ROOT PRJ_ROOT="${repo}" APP_CONFIG="${config_file}" \
  "${source_dir}/build/vault-commit.sh" --dry-run >"${repo}/config-output" 2>&1; then
  printf '%s\n' 'Expected config-selected invalid note to block commit' >&2
  exit 1
fi
rg -F 'external/public/memory/config-selected-invalid.md: frontmatter:' "${repo}/config-output"
if env -u APP_VAULT_ROOT -u APP_CONFIG PRJ_ROOT="${repo}" \
  "${source_dir}/build/vault-commit.sh" --dry-run --config "${config_file}" >"${repo}/explicit-config-output" 2>&1; then
  printf '%s\n' 'Expected explicit-config invalid note to block commit' >&2
  exit 1
fi
rg -F 'external/public/memory/config-selected-invalid.md: frontmatter:' "${repo}/explicit-config-output"
if env -u APP_VAULT_ROOT -u APP_CONFIG PRJ_ROOT="${repo}" \
  "${source_dir}/build/vault-commit.sh" --config "${repo}/missing.toml" >"${repo}/missing-config-output" 2>&1; then
  printf '%s\n' 'Expected missing explicit config to fail' >&2
  exit 1
fi
rg -F 'could not read the vault config' "${repo}/missing-config-output"
rm "${repo}/external/public/memory/config-selected-invalid.md"
printf '\nConfig selected change.\n' >>"${repo}/external/public/memory/external.md"
printf 'still staged\n' >>unrelated.txt
git add unrelated.txt
before=$(git rev-parse HEAD)
env -u APP_VAULT_ROOT PRJ_ROOT="${repo}" APP_CONFIG="${config_file}" \
  "${source_dir}/build/vault-commit.sh" >"${repo}/config-commit-output"
git cat-file -e 'HEAD:external/public/memory/external.md'
git show 'HEAD:external/public/memory/external.md' | rg -F 'Config selected change.'
git diff --cached --quiet -- unrelated.txt && exit 1
after=$(git rev-parse HEAD)
[ "${after}" != "${before}" ]

# A vault at its Git root uses public/ directly as the repository prefix.
repo2=$(mktemp -d)
mkdir -p "${repo2}/build" "${repo2}/public/memory"
cp "${source_dir}/build/validate-vault.sh" "${source_dir}/build/vault-commit.sh" \
  "${source_dir}/build/check-skill-companion-bodies.py" \
  "${source_dir}/build/validate-skill-bundles.py" "${repo2}/build/"
cp "${source_dir}/.rumdl.toml" "${repo2}/"
cd "${repo2}"
git init -q
git config user.name 'Vault test'
git config user.email 'vault-test@example.invalid'
cat >public/memory/root.md <<'NOTE'
---
id: fact-root-vault
type: fact
title: Root vault
created: 2020-01-01
modified: 2020-01-01
author: manual
source_tool: manual
visibility: public
lifecycle: draft
tags: []
---

Original.
NOTE
git add .
git commit -qm 'Initial root vault'
printf '\nRoot change.\n' >>public/memory/root.md
PRJ_ROOT="${repo2}" APP_VAULT_ROOT="${repo2}" build/vault-commit.sh >"${repo2}/output"
git show 'HEAD:public/memory/root.md' | rg -F "modified: ${today}"
git show 'HEAD:public/memory/root.md' | rg -F 'Root change.'
printf '%s\n' 'vault commit helper: passed'
