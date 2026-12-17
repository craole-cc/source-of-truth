#!/bin/sh
#DOC Validate and commit public notes from the selected vault. Use --dry-run to preview and --include-moves for moves.
set -eu

dry_run=false
include_moves=false
config_file=
explicit_root=
while [ "$#" -gt 0 ]; do
  case $1 in
  --dry-run)
    dry_run=true
    shift
    ;;
  --include-moves)
    include_moves=true
    shift
    ;;
  --config)
    if [ "$#" -lt 2 ] || [ -z "$2" ]; then
      printf 'usage: %s [--dry-run] [--include-moves] [--config FILE | --vault-root PATH]\n' "$0" >&2
      exit 2
    fi
    config_file=$2
    shift 2
    ;;
  --vault-root)
    if [ "$#" -lt 2 ] || [ -z "$2" ]; then
      printf 'usage: %s [--dry-run] [--include-moves] [--config FILE | --vault-root PATH]\n' "$0" >&2
      exit 2
    fi
    explicit_root=$2
    shift 2
    ;;
  *)
    printf 'usage: %s [--dry-run] [--include-moves] [--config FILE | --vault-root PATH]\n' "$0" >&2
    exit 2
    ;;
  esac
done
if [ -n "${config_file}" ] && [ -n "${explicit_root}" ]; then
  printf '%s\n' 'vault-commit: --config and --vault-root cannot be used together' >&2
  exit 2
fi
script_dir=$(CDPATH='' cd "$(dirname "$0")" && pwd -P)
PRJ_ROOT=${PRJ_ROOT:-$(dirname "${script_dir}")}
PRJ_ROOT=$(CDPATH='' cd "${PRJ_ROOT}" && pwd -P)
export PRJ_ROOT
# Run the Rust validator against the resolved root: the checkout's xtask
# interface when available, otherwise a prebuilt validator placed beside this
# script (isolated fixture repositories).
validate_vault() {
  if [ -f "$(dirname "${script_dir}")/Cargo.toml" ]; then
    cargo run --quiet --locked --manifest-path "$(dirname "${script_dir}")/Cargo.toml" \
      -p xtask --bin validate-vault -- --vault-root "$1"
  elif [ -x "${script_dir}/validate-vault" ]; then
    "${script_dir}/validate-vault" --vault-root "$1"
  else
    printf '%s\n' 'vault-commit: validate-vault is unavailable' >&2
    return 1
  fi
}
# Resolve the vault through the same precedence as the app where the
# toolchain is available (APP_VAULT_ROOT, selected config, then
# <project>/notes); otherwise fall back to APP_VAULT_ROOT or the default.
if [ -n "${explicit_root}" ]; then
  VAULT_ROOT=${explicit_root}
elif [ -x "${script_dir}/toolchain.sh" ] && [ -f "$(dirname "${script_dir}")/configuration/Cargo.toml" ]; then
  toolchain_root=$(dirname "${script_dir}")
  vault_project_root=${PRJ_ROOT}
  if [ -n "${config_file}" ]; then
    VAULT_ROOT=$(PRJ_ROOT="${toolchain_root}" "${script_dir}/toolchain.sh" vault-root "${vault_project_root}" "${config_file}") || exit 1
  else
    VAULT_ROOT=$(PRJ_ROOT="${toolchain_root}" "${script_dir}/toolchain.sh" vault-root "${vault_project_root}") || exit 1
  fi
elif [ -n "${config_file}" ]; then
  printf '%s\n' 'vault-commit: --config requires toolchain.sh from the project checkout' >&2
  exit 2
elif [ -n "${APP_VAULT_ROOT:-}" ]; then
  VAULT_ROOT=${APP_VAULT_ROOT}
else
  VAULT_ROOT=${PRJ_ROOT}/notes
fi
[ -d "${VAULT_ROOT}" ] || {
  printf '%s\n' "vault-commit: vault directory does not exist: ${VAULT_ROOT}" >&2
  exit 1
}
VAULT_ROOT=$(CDPATH='' cd "${VAULT_ROOT}" && pwd -P)
vault_git=$(git -C "${VAULT_ROOT}" rev-parse --show-toplevel 2>/dev/null) || {
  printf '%s\n' "vault-commit: vault is not inside a git repository: ${VAULT_ROOT}" >&2
  exit 1
}
vault_git=$(CDPATH='' cd "${vault_git}" && pwd -P)
vault_rel=${VAULT_ROOT#"${vault_git}"}
vault_rel=${vault_rel#/}
if [ -n "${vault_rel}" ]; then
  public_prefix="${vault_rel}/public"
else
  public_prefix=public
fi
export public_prefix
cd "${vault_git}"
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
          "${public_prefix}"/*.md:*|*:"${public_prefix}"/*.md)
            printf "  %s\n  %s\n" "$record" "$destination" >> "$tmp_dir/warnings"
            : > "$tmp_dir/deleted"
            if [ "$include_moves" = true ]; then
              case "$record" in "${public_prefix}"/*.md) ;; *) printf "vault-commit: rename crosses public boundary: %s\n" "$record" >&2; exit 1 ;; esac
              case "$destination" in "${public_prefix}"/*.md) ;; *) printf "vault-commit: rename crosses public boundary: %s\n" "$destination" >&2; exit 1 ;; esac
              case "$record:$destination" in
                "${public_prefix}"/_templates/*:*|"${public_prefix}"/*/_templates/*:*|*:"${public_prefix}"/_templates/*|*:"${public_prefix}"/*/_templates/*)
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
          "${public_prefix}"/*.md)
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
          "${public_prefix}"/*.md)
            printf "  %s\n" "$path" >> "$tmp_dir/warnings"
            : > "$tmp_dir/deleted"
            if [ "$include_moves" = true ]; then
              case "$path" in
                "${public_prefix}"/_templates/*|"${public_prefix}"/*/_templates/*)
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
validate_vault "${VAULT_ROOT}"

files="${tmp_dir}/files"
: >"${files}"
export files
export GIT_LITERAL_PATHSPECS=1
if [ -d "${public_prefix}" ]; then
  find "${public_prefix}" -type d -name _templates -prune -o -type f -name '*.md' -exec sh -c '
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
fi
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
validate_vault "${VAULT_ROOT}"
if [ -s "${tmp_dir}/add" ]; then
  git add -A --pathspec-from-file="${tmp_dir}/add" --pathspec-file-nul
fi
git commit --only --pathspec-from-file="${tmp_dir}/commit" --pathspec-file-nul -m 'Update public vault notes'
