#!/bin/sh
#DOC Exercise vault commits using an isolated temporary Git repository.
set -eu
repo=$(mktemp -d)
trap 'rm -rf "$repo"' EXIT HUP INT TERM
source_dir=$(CDPATH='' cd "$(dirname "$0")/.." && pwd -P)
mkdir -p "$repo/scripts" "$repo/library/public"
cp "$source_dir/scripts/validate-vault.sh" "$source_dir/scripts/vault-commit.sh" "$repo/scripts/"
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
printf 'changed\n' >>library/public/note.md
sed 's/fact-vault-test/fact-vault-test-new/' library/public/note.md >library/public/new.md
printf 'unrelated staged\n' >>unrelated.txt
git add unrelated.txt
before=$(git rev-parse HEAD)
PRJ_ROOT="$repo" scripts/vault-commit.sh --dry-run
[ "$(git rev-parse HEAD)" = "$before" ]
rg -q '^modified: 2020-01-01$' library/public/note.md
PRJ_ROOT="$repo" scripts/vault-commit.sh
[ "$(git show HEAD:library/public/note.md | rg '^modified:')" = "modified: $(date +%F)" ]
git cat-file -e HEAD:library/public/new.md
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
