#!/bin/sh
#DOC Validate and commit public Markdown notes. Use --dry-run to preview and --include-moves for moves.
set -eu

dry_run=false
include_moves=false
for argument; do
  case "${argument}" in
  --dry-run) dry_run=true ;;
  --include-moves) include_moves=true ;;
  *)
    printf 'usage: %s [--dry-run] [--include-moves]\n' "$0" >&2
    exit 2
    ;;
  esac
done
script_dir=$(CDPATH='' cd "$(dirname "$0")" && pwd -P)
PRJ_ROOT=${PRJ_ROOT:-$(dirname "${script_dir}")}
PRJ_ROOT=$(CDPATH='' cd "${PRJ_ROOT}" && pwd -P)
export PRJ_ROOT
cd "${PRJ_ROOT}"
git_root=$(git rev-parse --show-toplevel) || exit 1
[ "${git_root}" = "${PRJ_ROOT}" ] || {
  printf '%s\n' 'vault-commit: PRJ_ROOT must be the Git repository root' >&2
  exit 1
}
tmp_dir=$(mktemp -d "${TMPDIR:-/tmp}/vault-commit.XXXXXXXX")
trap 'rm -rf "$tmp_dir"' EXIT HUP INT TERM
git status --porcelain=v1 -z --untracked-files=all >"${tmp_dir}/status"
export tmp_dir include_moves
: >"${tmp_dir}/moves"
# xargs preserves each NUL-delimited status record as one argument. Rename and
# copy records carry a second path; retain that state even across batches.
# shellcheck disable=SC2016
xargs -0 sh -c '
  set -e
  for record do
    if [ -f "$tmp_dir/next-path" ]; then
      kind=$(cat "$tmp_dir/next-path")
      destination=$(cat "$tmp_dir/destination")
      destination=${destination%X}
      rm "$tmp_dir/next-path" "$tmp_dir/destination"
      if [ "$kind" = rename ]; then
        case "$record:$destination" in
          library/public/*.md:*|*:library/public/*.md)
            printf "  %s\n  %s\n" "$record" "$destination" >> "$tmp_dir/warnings"
            : > "$tmp_dir/deleted"
            if [ "$include_moves" = true ]; then
              case "$record" in library/public/*.md) ;; *) printf "vault-commit: rename crosses public boundary: %s\n" "$record" >&2; exit 1 ;; esac
              case "$destination" in library/public/*.md) ;; *) printf "vault-commit: rename crosses public boundary: %s\n" "$destination" >&2; exit 1 ;; esac
              case "$record:$destination" in
                library/public/_templates/*:*|library/public/*/_templates/*:*|*:library/public/_templates/*|*:library/public/*/_templates/*)
                  printf "vault-commit: handle template moves manually\n" >&2; exit 1 ;;
              esac
              if [ -L "$destination" ] || { [ -e "$destination" ] && [ ! -f "$destination" ]; }; then
                printf "vault-commit: rename destination is not a regular note: %s\n" "$destination" >&2
                exit 1
              fi
              printf "%s\0%s\0" "$record" "$destination" >> "$tmp_dir/moves"
              blob=$(git rev-parse --verify "HEAD:$record")
              : > "$tmp_dir/deleted.$blob"
            fi
            ;;
        esac
        case "$destination" in
          library/public/*.md)
            digest=$(printf "%s" "$destination" | sha256sum)
            : > "$tmp_dir/skip.${digest%% *}"
            ;;
        esac
      fi
      continue
    fi
    status=${record%"${record#??}"}
    path=${record#???}
    case "$status" in
      *R*) printf rename > "$tmp_dir/next-path"; printf "%sX" "$path" > "$tmp_dir/destination" ;;
      *C*) printf copy > "$tmp_dir/next-path"; printf "%sX" "$path" > "$tmp_dir/destination" ;;
      *D*)
        case "$path" in
          library/public/*.md)
            printf "  %s\n" "$path" >> "$tmp_dir/warnings"
            : > "$tmp_dir/deleted"
            if [ "$include_moves" = true ]; then
              case "$path" in
                library/public/_templates/*|library/public/*/_templates/*)
                  printf "vault-commit: handle template deletions manually\n" >&2; exit 1 ;;
              esac
              printf "%s\0" "$path" >> "$tmp_dir/moves"
              blob=$(git rev-parse --verify "HEAD:$path")
              : > "$tmp_dir/deleted.$blob"
            fi
            ;;
        esac
        ;;
    esac
  done
' sh <"${tmp_dir}/status"
if [ -s "${tmp_dir}/warnings" ]; then
  printf '%s\n' 'vault-commit: not committed: deleted/renamed, handle manually:'
  cat "${tmp_dir}/warnings"
  if [ "${include_moves}" = false ]; then
    printf '%s\n' 're-run with --include-moves to commit these'
  fi
fi
"${script_dir}/validate-vault.sh" --vault-root "${PRJ_ROOT}/library"

files="${tmp_dir}/files"
: >"${files}"
export files
export GIT_LITERAL_PATHSPECS=1
find library/public -type d -name _templates -prune -o -type f -name '*.md' -exec sh -c '
  for file do
    digest=$(printf "%s" "$file" | sha256sum)
    if [ "$include_moves" = false ] && [ -f "$tmp_dir/skip.${digest%% *}" ]; then continue; fi
    if git ls-files --error-unmatch -- "$file" >/dev/null 2>&1; then
      if git diff --quiet HEAD -- "$file"; then continue; fi
    elif (unset GIT_LITERAL_PATHSPECS; git check-ignore -q -- "$file"); then
      continue
    elif [ "$include_moves" = false ] && [ -f "$tmp_dir/deleted" ]; then
      printf "vault-commit: skipping untracked note while deletions or renames exist: %s\n" "$file"
      continue
    fi
    if [ "$include_moves" = true ]; then
      blob=$(git hash-object --no-filters -- "$file")
      original=$(git rev-parse --verify "HEAD:$file" 2>/dev/null || true)
      if [ -z "$original" ] && [ -f "$tmp_dir/deleted.$blob" ]; then
        printf "%s\0" "$file" >> "$tmp_dir/moves"
        continue
      fi
      if [ -n "$original" ] && [ "$original" = "$blob" ]; then
        printf "%s\0" "$file" >> "$tmp_dir/moves"
        continue
      fi
    fi
    printf "%s\0" "$file" >> "$files"
    printf "%s\n" "$file"
  done
' sh {} +
if [ ! -s "${files}" ] && [ ! -s "${tmp_dir}/moves" ]; then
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
' sh <"${files}"
: >"${tmp_dir}/commit"
: >"${tmp_dir}/add"
# Already-staged deletions have no index entry for git add to match.
# shellcheck disable=SC2016
cat "${files}" "${tmp_dir}/moves" | xargs -0 sh -c '
  for file do
    digest=$(printf "%s" "$file" | sha256sum)
    if [ -f "$tmp_dir/seen.${digest%% *}" ]; then continue; fi
    : > "$tmp_dir/seen.${digest%% *}"
    printf "%s\0" "$file" >> "$tmp_dir/commit"
    if [ -e "$file" ] || git ls-files --error-unmatch -- "$file" >/dev/null 2>&1; then
      printf "%s\0" "$file" >> "$tmp_dir/add"
    fi
  done
' sh
if [ "${include_moves}" = true ]; then
  printf '%s\n' 'vault-commit: paths to stage:'
  if [ -s "${tmp_dir}/add" ]; then xargs -0 -n 1 printf '  %s\n' <"${tmp_dir}/add"; fi
  printf '%s\n' 'vault-commit: paths to commit (including already-staged deletions):'
  xargs -0 -n 1 printf '  %s\n' <"${tmp_dir}/commit"
fi
if [ "${dry_run}" = true ]; then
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
' sh <"${files}"
"${script_dir}/validate-vault.sh" --vault-root "${PRJ_ROOT}/library"
if [ -s "${tmp_dir}/add" ]; then
  git add -A --pathspec-from-file="${tmp_dir}/add" --pathspec-file-nul
fi
git commit --only --pathspec-from-file="${tmp_dir}/commit" --pathspec-file-nul -m 'Update public vault notes'
