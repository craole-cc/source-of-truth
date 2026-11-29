#!/bin/sh
#DOC Verify template directories are skipped only inside the public vault.
set -eu
root=$(mktemp -d)
trap 'rm -rf "$root"' EXIT HUP INT TERM
mkdir -p "${root}/library/public/folder/_templates/nested" "${root}/library/entries/_templates"
printf 'invalid template\n' >"${root}/library/public/folder/_templates/nested/template.md"
PRJ_ROOT="${root}" "$(dirname "$0")/../.build/validate-vault.sh"
printf 'invalid entry\n' >"${root}/library/entries/_templates/entry.md"
if PRJ_ROOT="${root}" "$(dirname "$0")/../.build/validate-vault.sh" >"${root}/result"; then
  printf '%s\n' 'Expected a violation outside public templates' >&2
  exit 1
fi
rg -F 'frontmatter: file must begin with --- on the first line' "${root}/result"
printf '%s\n' 'validator template exemption: passed'
