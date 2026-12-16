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
ENTRIES=${TMP_DIR}/entries
FILES=${TMP_DIR}/files
BUNDLE_RECORDS=${TMP_DIR}/bundle-records
: >"${VIOLATIONS}"
: >"${IDS}"
: >"${ENTRIES}"
: >"${BUNDLE_RECORDS}"

# Public interfaces mount the whole tree. Refuse links rather than trusting
# consumers to enforce the same visibility boundary when resolving targets.
if [ -d "${VAULT_ROOT}/public" ]; then
  _tmp=$(mktemp) || exit 1
  find "${VAULT_ROOT}/public" -type l -print >"${_tmp}"
  _rc=$?
  while IFS= read -r link; do
    printf '%s: visibility: symlinks are not allowed in public/\n' "${link}"
  done <"${_tmp}" >>"${VIOLATIONS}"
  rm -f "${_tmp}"
  [ "${_rc}" -eq 0 ] || exit "${_rc}"
fi

backup_dirs=${BACKUP_DIRS:-$(PRJ_ROOT="${PRJ_ROOT}" "${SCRIPT_DIR}/toolchain.sh" backup-dirs)}
backup_main=$(printf '%s\n' "${backup_dirs}" | sed -n '1p')
backup_legacy=$(printf '%s\n' "${backup_dirs}" | sed -n '2p')
find "${VAULT_ROOT}" \
  -type d \( -path "${VAULT_ROOT}/.meta" \
    -o -path "${VAULT_ROOT}/${backup_main}" -o -regex "^${VAULT_ROOT}/${backup_main}-[0-9]+$" \
    -o -path "${VAULT_ROOT}/${backup_legacy}" -o -regex "^${VAULT_ROOT}/${backup_legacy}-[0-9]+$" \
  -o -path "${VAULT_ROOT}/public/_templates" \
  -o -path "${VAULT_ROOT}/public/skills/*" -o -path "${VAULT_ROOT}/internal/skills/*" \
  -o -path "${VAULT_ROOT}/private/skills/*" \) -prune -o \
  -type f -name '*.md' -print >"${FILES}"

if ! python3 "${SCRIPT_DIR}/validate-skill-bundles.py" "${VAULT_ROOT}" "${BUNDLE_RECORDS}" >>"${VIOLATIONS}"; then
  printf '%s\n' 'skill bundle validation failed: helper could not complete' >>"${VIOLATIONS}"
fi
cat "${BUNDLE_RECORDS}" >>"${ENTRIES}"
awk -F '\t' 'NF >= 5 { printf "%s\t%s\n", $1, $5 }' "${BUNDLE_RECORDS}" >>"${IDS}"

if [ -r "${BUNDLE_RECORDS}" ]; then
  ENTRY_COUNT=$(wc -l <"${BUNDLE_RECORDS}")
  ENTRY_COUNT=$((ENTRY_COUNT))   # strips leading spaces, validates it's numeric
else
  printf '%s: cannot read bundle records: %s\n' "$0" "${BUNDLE_RECORDS}" >&2
  exit 1
fi

while IFS= read -r file; do
  ENTRY_COUNT=$((ENTRY_COUNT + 1))
  awk -v path="${file}" -v ids_file="${IDS}" -v entries_file="${ENTRIES}" -v vault_root="${VAULT_ROOT}" '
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
        function string_list(value, inner, n, parts, i, item) {
            value = trim(value)
            if (value !~ /^\[.*\]$/) return 0
            inner = trim(substr(value, 2, length(value) - 2))
            if (inner == "") return 1
            n = split(inner, parts, ",")
            for (i = 1; i <= n; i++) {
                item = trim(parts[i])
                if (item !~ /^[A-Za-z0-9_.*?\/!+@-]+$/ && item !~ /^"[^"\[\]{},]+"$/ && item !~ /^\047[^\047\[\]{},]+\047$/) return 0
            }
            return 1
        }
        function quoted_skill_item(item, quote, i, character, next_character, digits, escaped) {
            item = trim(item)
            if (length(item) < 2) return 0
            quote = substr(item, 1, 1)
            if ((quote != "\047" && quote != "\"") || substr(item, length(item), 1) != quote) return 0
            for (i = 2; i < length(item); i++) {
                character = substr(item, i, 1)
                next_character = substr(item, i + 1, 1)
                if (quote == "\"" && character == "\\") {
                    if (i + 1 >= length(item)) return 0
                    i++
                    character = substr(item, i, 1)
                    if (character ~ /^[0abtnvfre "/\\N_LP]$/) continue
                    if (character == "x" || character == "u" || character == "U") {
                        digits = (character == "x" ? 2 : (character == "u" ? 4 : 8))
                        escaped = substr(item, i + 1, digits)
                        if (length(escaped) != digits || escaped !~ /^[0-9A-Fa-f]+$/) return 0
                        i += digits
                        continue
                    }
                    return 0
                }
                if (quote == "\047" && character == "\047") {
                    if (next_character == "\047" && i + 1 < length(item)) {
                        i++
                        continue
                    }
                    return 0
                }
                if (quote == "\"" && character == "\"") return 0
            }
            return 1
        }
        function skill_string_item(item, lower_item) {
            item = trim(item)
            if (substr(item, 1, 1) == "\047" || substr(item, 1, 1) == "\"") {
                return quoted_skill_item(item) && length(item) > 2
            }
            if (item !~ /^[A-Za-z0-9_.*?\/!+@-]+$/) return 0
            lower_item = tolower(item)
            if (lower_item ~ /^(null|true|false|yes|no|on|off|y|n|~)$/) return 0
            if (lower_item ~ /^[-+]?[0-9][0-9_]*$/ || lower_item ~ /^[-+]?0[b][01_]+$/ || lower_item ~ /^[-+]?0[o][0-7_]+$/ || lower_item ~ /^[-+]?0[x][0-9a-f_]+$/) return 0
            if (lower_item ~ /^[-+]?([0-9][0-9_]*\.[0-9_]*|\.[0-9][0-9_]*)([eE][-+]?[0-9]+)?$/ || lower_item ~ /^[-+]?[0-9][0-9_]*[eE][-+]?[0-9]+$/ || lower_item ~ /^[-+]?\.(inf|nan)$/) return 0
            return 1
        }
        function summary_string(value, lower_value) {
            value = trim(value)
            if (substr(value, 1, 1) == "\047" || substr(value, 1, 1) == "\"") return quoted_skill_item(value)
            lower_value = tolower(value)
            if (value ~ /^[\[{]/ || lower_value ~ /^(null|true|false|yes|no|on|off|y|n|~)$/) return 0
            if (lower_value ~ /^[-+]?[0-9][0-9_]*$/ || lower_value ~ /^[-+]?0[b][01_]+$/ || lower_value ~ /^[-+]?0[o][0-7_]+$/ || lower_value ~ /^[-+]?0[x][0-9a-f_]+$/) return 0
            if (lower_value ~ /^[-+]?([0-9][0-9_]*\.[0-9_]*|\.[0-9][0-9_]*)([eE][-+]?[0-9]+)?$/ || lower_value ~ /^[-+]?[0-9][0-9_]*[eE][-+]?[0-9]+$/ || lower_value ~ /^[-+]?\.(inf|nan)$/) return 0
            return 1
        }
        function skill_string_list(value, inner, item, quote, i, character, next_character) {
            value = trim(value)
            if (value !~ /^\[.*\]$/) return 0
            inner = trim(substr(value, 2, length(value) - 2))
            if (inner == "") return 1
            item = ""
            quote = ""
            for (i = 1; i <= length(inner); i++) {
                character = substr(inner, i, 1)
                next_character = substr(inner, i + 1, 1)
                if (quote != "") {
                    item = item character
                    if (quote == "\"" && character == "\\") {
                        item = item next_character
                        i++
                        continue
                    }
                    if (quote == "\047" && character == "\047" && next_character == "\047") {
                        item = item next_character
                        i++
                        continue
                    }
                    if (character == quote) quote = ""
                } else if (character == "\047" || character == "\"") {
                    quote = character
                    item = item character
                } else if (character == ",") {
                    if (!skill_string_item(item)) return 0
                    item = ""
                } else item = item character
            }
            return (quote == "" && skill_string_item(item))
        }
        function project_slug_list(value, inner, n, parts, i, item) {
            value = trim(value)
            if (value !~ /^\[.*\]$/) return 0
            inner = trim(substr(value, 2, length(value) - 2))
            if (inner == "") return 1
            n = split(inner, parts, ",")
            for (i = 1; i <= n; i++) {
                item = trim(parts[i])
                if (item ~ /^".*"$/ || item ~ /^\047.*\047$/) item = substr(item, 2, length(item) - 2)
                if (item !~ /^[a-z0-9]+(-[a-z0-9]+)*$/) return 0
            }
            return 1
        }
        function inline_scope(value, inner, item, name, list, comma) {
            value = trim(value)
            if (value !~ /^\{.*\}$/) return 0
            inner = trim(substr(value, 2, length(value) - 2))
            while (inner != "") {
                if (match(inner, /^(languages|paths|tasks|projects)[[:space:]]*:[[:space:]]*\[[^][]*\]/) != 1) return 0
                item = substr(inner, 1, RLENGTH)
                name = item
                sub(/:.*/, "", name)
                name = trim(name)
                if (scope_names[name]++) return 0
                list = item
                sub(/^[^:]*:/, "", list)
                if (name == "projects" ? !project_slug_list(list) : !string_list(list)) return 0
                inner = trim(substr(inner, RLENGTH + 1))
                if (inner != "") {
                    if (substr(inner, 1, 1) != ",") return 0
                    inner = trim(substr(inner, 2))
                    if (inner == "") return 0
                }
            }
            return 1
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
            types["rule"] = types["skill"] = 1
            visibilities["private"] = visibilities["internal"] = visibilities["public"] = 1
            lifecycles["draft"] = lifecycles["active"] = 1
            lifecycles["superseded"] = lifecycles["expired"] = 1
            tools["cursor"] = tools["claude-code"] = tools["codex"] = 1
            tools["hermes"] = tools["pi"] = tools["manual"] = 1

        }
        {
            line = $0
            sub(/\r$/, "", line)
            if (line ~ /-----BEGIN (RSA |EC |OPENSSH )?PRIVATE KEY-----/ || line ~ /gh[pousr]_[A-Za-z0-9_]{20,}/ || line ~ /glpat-[A-Za-z0-9_-]{20,}/) {
                violation("secrets", "possible private key or provider token")
            }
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
                    raw_fields[key] = trim(value)
                    present[key] = 1
                    block_key = key
                    if (key == "scope") {
                        scope_list = 0
                        scope_valid = (trim(value) == "" ? 0 : inline_scope(value))
                    }
                    if (key == "enforced_by") {
                        enforced_valid = (trim(value) == "" ? 0 : string_list(value))
                    }
                    if (key == "tools" || key == "agents" || key == "secrets") {
                        list_valid[key] = (trim(value) == "" ? 0 : skill_string_list(value))
                        if (trim(value) == "") list_block[key] = 1
                    }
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
                if (block_key == "scope") {
                    if (fields["scope"] != "") scope_bad = 1
                    else if (line ~ /^  (languages|paths|tasks|projects):[[:space:]]*\[[^][]*\][[:space:]]*$/) {
                        if (scope_waiting) scope_bad = 1
                        scope_list = 0
                        scope_line = line
                        sub(/^  /, "", scope_line)
                        scope_name = scope_line
                        sub(/:.*/, "", scope_name)
                        sub(/^[^:]*:/, "", scope_line)
                        if (scope_names[scope_name]++ || (scope_name == "projects" ? !project_slug_list(scope_line) : !string_list(scope_line))) scope_bad = 1
                        scope_valid = 1
                    } else if (line ~ /^  (languages|paths|tasks|projects):[[:space:]]*$/) {
                        if (scope_waiting) scope_bad = 1
                        scope_name = line
                        sub(/^  /, "", scope_name)
                        sub(/:.*/, "", scope_name)
                        if (scope_names[scope_name]++) scope_bad = 1
                        scope_waiting = 1
                        scope_list = 1
                        scope_valid = 1
                    } else if (line ~ /^    -[[:space:]]+[^[:space:]].*$/ && scope_list) {
                        if (scope_name == "projects") {
                            scope_item = line
                            sub(/^    -[[:space:]]+/, "", scope_item)
                            scope_item = scalar(scope_item)
                            if (scope_item !~ /^[a-z0-9]+(-[a-z0-9]+)*$/) scope_bad = 1
                        }
                        scope_waiting = 0
                    } else scope_bad = 1
                } else if (block_key == "enforced_by") {
                    if (fields["enforced_by"] != "" || line !~ /^  -[[:space:]]+[^[:space:]].*$/) enforced_bad = 1
                    else enforced_valid = 1
                } else if (block_key == "tools" || block_key == "agents" || block_key == "secrets") {
                    if (!list_block[block_key] || line !~ /^  -[[:space:]]+[^[:space:]].*$/) list_bad[block_key] = 1
                    else {
                        list_item = line
                        sub(/^  -[[:space:]]+/, "", list_item)
                        if (!skill_string_item(list_item)) list_bad[block_key] = 1
                        else list_valid[block_key] = 1
                    }
                }
                if (tags_block && line ~ /^[[:space:]]+-([[:space:]].*)?$/) {
                    tag_items++
                } else if (block_key != "scope" && block_key != "enforced_by" && line !~ /^[[:space:]]+-([[:space:]].*)?$/ && line !~ /^[[:space:]]+[A-Za-z_][A-Za-z0-9_-]*:[[:space:]].*$/) {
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
                if (id !~ /^(fact|preference|decision|project|person|procedure|rule|skill)-[a-z0-9-]+$/) {
                    violation("id", "must match (fact|preference|decision|project|person|procedure|rule|skill)-[a-z0-9-]+")
                } else if (fields["type"] == "skill" && id !~ /^skill-[a-z0-9]+(-[a-z0-9]+)*$/) {
                    violation("id", "skill IDs must use a lowercase hyphen-separated slug")
                } else {
                    printf "%s\t%s\n", id, path >> ids_file
                    printf "%s\t%s\t%s\t%s\t%s\n", id, fields["type"], fields["visibility"], fields["companion"], path >> entries_file
                }
            }
            if (present["type"] && !types[fields["type"]]) {
                violation("type", "must be fact, preference, decision, project, person, procedure, rule, or skill")
            }
            if (present["id"] && present["type"] && index(fields["id"], fields["type"] "-") != 1) {
                violation("id", "must start with the entry type followed by a hyphen")
            }
            if (fields["type"] == "rule") {
                if (!present["summary"] || fields["summary"] == "" || fields["summary"] ~ /^[>|]/) violation("summary", "rule requires a non-empty single-line summary")
                if (!present["version"] || fields["version"] !~ /^[1-9][0-9]*$/) violation("version", "rule requires a positive integer version")
                if (!present["scope"] || !scope_valid || scope_bad || scope_waiting) violation("scope", "rule requires a mapping of scope names to string lists")
                if (present["always"] && fields["always"] != "true" && fields["always"] != "false") violation("always", "must be true or false")
                if (present["enforced_by"] && (!enforced_valid || enforced_bad)) violation("enforced_by", "must be a list of tool names")
            }
            if (fields["type"] == "skill") {
                if (present["title"] && !summary_string(raw_fields["title"])) violation("title", "must be a YAML string")
                if (!present["description"] || fields["description"] == "" || fields["description"] ~ /^[>|]/ || !summary_string(raw_fields["description"])) violation("description", "skill requires a non-empty single-line description")
                for (i = 1; i <= 3; i++) {
                    key = (i == 1 ? "tools" : (i == 2 ? "agents" : "secrets"))
                    if (!present[key] || !list_valid[key] || list_bad[key]) violation(key, "skill requires a string list")
                }
                if (!present["version"] || fields["version"] !~ /^[1-9][0-9]*$/) violation("version", "skill requires a positive integer version")
                if (!present["status"] || (fields["status"] != "draft" && fields["status"] != "active" && fields["status"] != "deprecated")) violation("status", "must be draft, active, or deprecated")
                if (present["companion"] && fields["companion"] !~ /^skill-[a-z0-9]+(-[a-z0-9]+)*$/) violation("companion", "must be the ID of a private skill")
            } else if (present["companion"]) {
                violation("companion", "is only valid for skill entries")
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
                        violation("visibility", "file is in " first "/ but visibility is " visibility)
                    }
                    rest = substr(rel, length(first) + 2)
                    area = rest
                    sub("/.*", "", area)
                    expected = (fields["type"] == "rule" ? "rules" : (fields["type"] == "skill" ? "skills" : "memory"))
                    if (area != expected || rest !~ /\//) violation("placement", "entry must be under " first "/" expected "/")
                } else {
                    violation("visibility", "file is not under public/, internal/, or private/")
                }
            }
        }
    ' "${file}" >>"${VIOLATIONS}"
done <"${FILES}"

awk -F '\t' '
    NF >= 5 {
        id = $1
        entry_type[id] = $2
        visibility[id] = $3
    }
    END {
        while ((getline line < ARGV[1]) > 0) {
            split(line, fields, "\t")
            if (fields[4] != "") {
                if ((fields[4] in entry_type) && (entry_type[fields[4]] != "skill" || visibility[fields[4]] != "private")) {
                    printf "%s: companion: %s must identify a private skill\n", fields[5], fields[4]
                }
            }
        }
        close(ARGV[1])
    }
' "${ENTRIES}" >>"${VIOLATIONS}"

python3 "${SCRIPT_DIR}/check-skill-companion-bodies.py" "${ENTRIES}" >>"${VIOLATIONS}"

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
