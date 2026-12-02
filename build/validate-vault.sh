#!/bin/sh
#DOC Validate vault Markdown; use --config FILE or --vault-root PATH to select the vault.
set -eu

SCRIPT_DIR=$(CDPATH='' cd "$(dirname "$0")" && pwd -P)
PRJ_ROOT=${PRJ_ROOT:-$(dirname "${SCRIPT_DIR}")}
: "${PRJ_ROOT:?PRJ_ROOT is not set and could not be resolved}"
PRJ_ROOT=$(CDPATH='' cd "${PRJ_ROOT}" && pwd -P)
config_file=
explicit_root=
if [ "$#" -gt 0 ]; then
  if [ "$#" -ne 2 ] || [ -z "$2" ]; then
    printf 'usage: %s [--config FILE | --vault-root PATH]\n' "$0" >&2
    exit 2
  fi
  case $1 in
  --config) config_file=$2 ;;
  --vault-root) explicit_root=$2 ;;
  *)
    printf 'usage: %s [--config FILE | --vault-root PATH]\n' "$0" >&2
    exit 2
    ;;
  esac
fi
if [ -n "${explicit_root}" ]; then
  VAULT_ROOT=${explicit_root}
else
  # Resolve through the same Rust configuration code as the application.
  toolchain_root=$(dirname "${SCRIPT_DIR}")
  vault_project_root=${PRJ_ROOT}
  if [ -n "${config_file}" ]; then
    VAULT_ROOT=$(PRJ_ROOT="${toolchain_root}" "${SCRIPT_DIR}/toolchain.sh" vault-root "${vault_project_root}" "${config_file}")
  else
    VAULT_ROOT=$(PRJ_ROOT="${toolchain_root}" "${SCRIPT_DIR}/toolchain.sh" vault-root "${vault_project_root}")
  fi
fi
VAULT_ROOT=$(CDPATH='' cd "${VAULT_ROOT}" && pwd -P)

TMP_BASE=${TMPDIR:-/tmp}
TMP_DIR=${TMP_BASE}/validate-vault.$$
umask 077
if ! mkdir "${TMP_DIR}"; then
  printf '%s\n' "validate-vault: cannot create temporary directory: ${TMP_DIR}" >&2
  exit 1
fi
trap 'rm -rf "$TMP_DIR"' 0 HUP INT TERM

VIOLATIONS=${TMP_DIR}/violations
IDS=${TMP_DIR}/ids
FILES=${TMP_DIR}/files
: >"${VIOLATIONS}"
: >"${IDS}"

find "${VAULT_ROOT}" \
  -type d \( -name .meta -o \( -name _templates -a -path "${VAULT_ROOT}/public/*" \) \) -prune -o \
  -type f -name '*.md' ! -name '.*' -print >"${FILES}"

ENTRY_COUNT=0
while IFS= read -r file; do
  ENTRY_COUNT=$((ENTRY_COUNT + 1))
  awk -v path="${file}" -v ids_file="${IDS}" -v vault_root="${VAULT_ROOT}" '
        function trim(value) {
            sub(/^[[:space:]]+/, "", value)
            sub(/[[:space:]]+$/, "", value)
            return value
        }
        function scalar(value) {
            value = trim(value)
            if (value ~ /^\047.*\047$/ || value ~ /^".*"$/) {
                value = substr(value, 2, length(value) - 2)
            }
            return value
        }
        function violation(field, reason) {
            printf "%s: %s: %s\n", path, field, reason
        }
        BEGIN {
            required[1] = "id"
            required[2] = "type"
            required[3] = "title"
            required[4] = "created"
            required[5] = "modified"
            required[6] = "author"
            required[7] = "source_tool"
            required[8] = "visibility"
            required[9] = "lifecycle"
            required[10] = "tags"
            types["fact"] = types["preference"] = types["decision"] = 1
            types["project"] = types["person"] = types["procedure"] = 1
            visibilities["private"] = visibilities["internal"] = visibilities["public"] = 1
            lifecycles["draft"] = lifecycles["active"] = 1
            lifecycles["superseded"] = lifecycles["expired"] = 1
            tools["cursor"] = tools["claude-code"] = tools["codex"] = 1
            tools["hermes"] = tools["pi"] = tools["manual"] = 1

        }
        {
            line = $0
            sub(/\r$/, "", line)
            if (NR == 1 && line != "---") {
                violation("frontmatter", "file must begin with --- on the first line")
                bad_header = 1
                exit
            }
            if (NR == 1) {
                next
            }
            if (closed) {
                next
            }
            if (line == "---") {
                closed = 1
                next
            }
            if (line ~ /^[[:space:]]*$/) {
                next
            }
            if (line ~ /^[^[:space:]][^:]*:[[:space:]]*/) {
                key = line
                sub(/:.*/, "", key)
                value = line
                sub(/^[^:]*:[[:space:]]*/, "", value)
                if (key !~ /^[A-Za-z_][A-Za-z0-9_-]*$/) {
                    violation("frontmatter", "invalid key/value line: " line)
                } else {
                    fields[key] = scalar(value)
                    present[key] = 1
                    if (key == "tags") {
                        tag_raw = trim(value)
                        if (tag_raw ~ /^\[.*\]$/) {
                            tags_valid = 1
                        } else if (tag_raw == "") {
                            tags_block = 1
                            tag_items = 0
                        }
                    } else {
                        tags_block = 0
                    }
                }
            } else if (line ~ /^[[:space:]]+/) {
                if (tags_block && line ~ /^[[:space:]]+-([[:space:]].*)?$/) {
                    tag_items++
                } else if (line !~ /^[[:space:]]+-([[:space:]].*)?$/ && line !~ /^[[:space:]]+[A-Za-z_][A-Za-z0-9_-]*:[[:space:]].*$/) {
                    violation("frontmatter", "invalid YAML-like block line: " line)
                }
            } else {
                violation("frontmatter", "invalid YAML-like key/value line: " line)
            }
        }
        END {
            if (bad_header) {
                exit
            }
            if (!closed) {
                violation("frontmatter", "missing closing --- delimiter")
                exit
            }
            if (tags_block && tag_items > 0) {
                tags_valid = 1
            }
            for (i = 1; i <= 10; i++) {
                key = required[i]
                if (!present[key]) {
                    violation(key, "required field is missing")
                }
            }
            if (present["id"]) {
                id = fields["id"]
                if (id !~ /^(fact|preference|decision|project|person|procedure)-[a-z0-9-]+$/) {
                    violation("id", "must match (fact|preference|decision|project|person|procedure)-[a-z0-9-]+")
                } else {
                    printf "%s\t%s\n", id, path >> ids_file
                }
            }
            if (present["type"] && !types[fields["type"]]) {
                violation("type", "must be fact, preference, decision, project, person, or procedure")
            }
            if (present["visibility"] && !visibilities[fields["visibility"]]) {
                violation("visibility", "must be private, internal, or public")
            }
            if (present["lifecycle"] && !lifecycles[fields["lifecycle"]]) {
                violation("lifecycle", "must be draft, active, superseded, or expired")
            }
            for (i = 1; i <= 2; i++) {
                key = (i == 1 ? "author" : "source_tool")
                if (present[key] && !tools[fields[key]]) {
                    printf "%s: %s: warning: unrecognized identifier %s\n", path, key, fields[key] > "/dev/stderr"
                }
            }
            if (present["created"] && fields["created"] !~ /^[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]$/) {
                violation("created", "must match YYYY-MM-DD")
            }
            if (present["modified"] && fields["modified"] !~ /^[0-9][0-9][0-9][0-9]-[0-9][0-9]-[0-9][0-9]$/) {
                violation("modified", "must match YYYY-MM-DD")
            }
            if (present["tags"] && !tags_valid) {
                violation("tags", "must be a bracketed list or non-empty block list")
            }
            if (present["visibility"]) {
                visibility = fields["visibility"]
                rel = substr(path, length(vault_root) + (vault_root == "/" ? 1 : 2))
                first = rel
                sub("/.*", "", first)
                if (first == "public" || first == "internal" || first == "private") {
                    if (first != visibility) {
                        violation("visibility", "file is in library/" first "/ but visibility is " visibility)
                    }
                } else {
                    violation("visibility", "file is not under library/public/, library/internal/, or library/private/")
                }
            }
        }
    ' "${file}" >>"${VIOLATIONS}"
done <"${FILES}"

awk -F '\t' '
    NF >= 2 {
        if ($1 in first_path) {
            printf "%s: id: duplicate %s also defined in %s\n", $2, $1, first_path[$1]
            failed = 1
        } else {
            first_path[$1] = $2
        }
    }
    END { exit failed }
' "${IDS}" >>"${VIOLATIONS}" || :

if [ -s "${VIOLATIONS}" ]; then
  sort "${VIOLATIONS}"
  VIOLATION_COUNT=$(wc -l <"${VIOLATIONS}" | tr -d '[:space:]')
  printf '%s violation(s)\n' "${VIOLATION_COUNT}"
  exit 1
fi

printf 'vault: %s entries valid\n' "${ENTRY_COUNT}"
