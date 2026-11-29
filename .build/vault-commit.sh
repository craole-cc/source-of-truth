#!/bin/sh
#DOC Validate and commit changed public Markdown notes. Use --dry-run to preview.
set -eu

case "${1-}" in
'') dry_run=false ;;
--dry-run) dry_run=true ;;
*)
  printf 'usage: %s [--dry-run]\n' "$0" >&2
  exit 2
  ;;
esac
[ "$#" -le 1 ] || {
  printf 'usage: %s [--dry-run]\n' "$0" >&2
  exit 2
}
script_dir=$(CDPATH='' cd "$(dirname "$0")" && pwd -P)
PRJ_ROOT=${PRJ_ROOT:-$(dirname "$script_dir")}
PRJ_ROOT=$(CDPATH='' cd "$PRJ_ROOT" && pwd -P)
export PRJ_ROOT
cd "$PRJ_ROOT"
[ "$(git rev-parse --show-toplevel)" = "$PRJ_ROOT" ] || {
  printf '%s\n' 'vault-commit: PRJ_ROOT must be the Git repository root' >&2
  exit 1
}
"$script_dir/validate-vault.sh"

tmp_dir=$(mktemp -d "${TMPDIR:-/tmp}/vault-commit.XXXXXXXX")
trap 'rm -rf "$tmp_dir"' EXIT HUP INT TERM
files="$tmp_dir/files"
: >"$files"
export files
export GIT_LITERAL_PATHSPECS=1
find library/public -type d -name _templates -prune -o -type f -name '*.md' -exec sh -c '
  for file do
    if git ls-files --error-unmatch -- "$file" >/dev/null 2>&1; then
      if git diff --quiet HEAD -- "$file"; then continue; fi
    elif (unset GIT_LITERAL_PATHSPECS; git check-ignore -q -- "$file"); then
      continue
    fi
    printf "%s\0" "$file" >> "$files"
    printf "%s\n" "$file"
  done
' sh {} +
if [ ! -s "$files" ]; then
  printf '%s\n' 'vault-commit: no changed public Markdown notes'
  exit 0
fi
export tmp_dir
# Format copies first and reject any change to non-whitespace content.
# shellcheck disable=SC2016
xargs -0 sh -c '
  set -e
  for file do
    index=$(printf "%s" "$file" | sha256sum)
    index=${index%% *}
    cp -p "$file" "$tmp_dir/$index.original"
    cp -p "$file" "$tmp_dir/$index.md"
    rumdl fmt --config "$PRJ_ROOT/.rumdl.toml" "$tmp_dir/$index.md" > "$tmp_dir/rumdl.log" 2>&1 || {
      cat "$tmp_dir/rumdl.log" >&2
      exit 1
    }
    for input in "$tmp_dir/$index.original" "$tmp_dir/$index.md"; do
      awk '\''
        {
          line = $0
          if (line ~ /^[[:space:]|:-]+$/ && line ~ /[|]/ && line ~ /-/) gsub(/-+/, "-", line)
          gsub(/[[:space:]]/, "", line)
          printf "%s", line
        }
      '\'' "$input" > "$input.normalized"
    done
    if ! cmp -s "$tmp_dir/$index.original.normalized" "$tmp_dir/$index.md.normalized"; then
      printf "vault-commit: rumdl would change content beyond whitespace or table alignment: %s\n" "$file" >&2
      exit 1
    fi
    if ! cmp -s "$tmp_dir/$index.original" "$tmp_dir/$index.md"; then
      printf "vault-commit: would reformat %s\n" "$file"
    fi
  done
' sh <"$files"
if [ "$dry_run" = true ]; then
  printf '%s\n' 'vault-commit: dry run; dates, index, and history unchanged'
  exit 0
fi

today=$(date +%F)
export today
# shellcheck disable=SC2016
xargs -0 sh -c '
  set -e
  for file do
    index=$(printf "%s" "$file" | sha256sum)
    index=${index%% *}
    if ! cmp -s "$file" "$tmp_dir/$index.original"; then
      printf "vault-commit: note changed during formatting: %s\n" "$file" >&2
      exit 1
    fi
    cp -p "$tmp_dir/$index.md" "$tmp_dir/note"
    awk -v today="$today" '\''
      NR == 1 { print; next }
      !closed && $0 == "---" { closed = 1 }
      !closed && /^modified:/ {
        value = $0
        sub(/^modified:[[:space:]]*/, "", value)
        gsub(/^["\047]|["\047]$/, "", value)
        if (value == today) print
        else print "modified: " today
        next
      }
      { print }
    '\'' "$tmp_dir/$index.md" > "$tmp_dir/note"
    if ! cmp -s "$file" "$tmp_dir/note"; then mv "$tmp_dir/note" "$file"; fi
  done
' sh <"$files"
"$script_dir/validate-vault.sh"
git add --pathspec-from-file="$files" --pathspec-file-nul
git commit --only --pathspec-from-file="$files" --pathspec-file-nul -m 'Update public vault notes'
