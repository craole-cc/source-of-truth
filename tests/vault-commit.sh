#!/bin/sh
#DOC Exercise vault commits using an isolated temporary Git repository.
set -eu
repo=$(mktemp -d)
trap 'rm -rf "$repo"' EXIT HUP INT TERM
source_dir=$(CDPATH='' cd "$(dirname "$0")/.." && pwd -P)
mkdir -p "$repo/scripts" "$repo/library/public"
cp "$source_dir/scripts/validate-vault.sh" "$source_dir/scripts/vault-commit.sh" "$repo/scripts/"
cp "$source_dir/.rumdl.toml" "$repo/"
cd "$repo"
git init -q
git config user.name 'Vault test'
git config user.email 'vault-test@example.invalid'
cat >library/public/note.md <<'NOTE'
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
printf 'before\n' >unrelated.txt
git add .
git commit -qm 'Initial test state'
printf 'changed   \n\n| Item | Value |\n| --- | --- |\n| A | B |\n' >>library/public/note.md
sed 's/fact-vault-test/fact-vault-test-new/' library/public/note.md >'library/public/Decision Test.md'
printf 'unrelated staged\n' >>unrelated.txt
git add unrelated.txt
before=$(git rev-parse HEAD)
PRJ_ROOT="$repo" scripts/vault-commit.sh --dry-run >"$repo/dry-run-output"
rg -F 'vault-commit: would reformat library/public/Decision Test.md' "$repo/dry-run-output"
rg -q 'changed   $' 'library/public/Decision Test.md'
[ "$(git rev-parse HEAD)" = "$before" ]
rg -q '^modified: 2020-01-01$' library/public/note.md
mkdir -p "$repo/fake-bin"
cat >"$repo/fake-bin/rumdl" <<'FAKE'
#!/bin/sh
printf '\nUnexpected content\n' >>"$4"
FAKE
chmod +x "$repo/fake-bin/rumdl"
if PATH="$repo/fake-bin:$PATH" PRJ_ROOT="$repo" scripts/vault-commit.sh >"$repo/unsafe-output" 2>&1; then
  printf '%s\n' 'Expected non-whitespace formatter changes to be rejected' >&2
  exit 1
fi
rg -F 'rumdl would change content beyond whitespace or table alignment' "$repo/unsafe-output"
[ "$(git rev-parse HEAD)" = "$before" ]
rg -q 'changed   $' 'library/public/Decision Test.md'
PRJ_ROOT="$repo" scripts/vault-commit.sh
[ "$(git show HEAD:library/public/note.md | rg '^modified:')" = "modified: $(date +%F)" ]
git cat-file -e 'HEAD:library/public/Decision Test.md'
git show 'HEAD:library/public/Decision Test.md' | rg -q '^changed$'
[ "$(git show HEAD:unrelated.txt)" = 'before' ]
git diff --cached --quiet -- unrelated.txt && exit 1
printf 'invalid\n' >library/public/invalid.md
before=$(git rev-parse HEAD)
if PRJ_ROOT="$repo" scripts/vault-commit.sh >"$repo/invalid-output"; then
  printf '%s\n' 'Expected invalid note to block commit' >&2
  exit 1
fi
[ "$(git rev-parse HEAD)" = "$before" ]
rg -F 'library/public/invalid.md: frontmatter:' "$repo/invalid-output"
printf '%s\n' 'vault commit helper: passed'
