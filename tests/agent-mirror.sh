#!/bin/sh
#DOC Verify the standalone agent mirror's full-vault and public-only snapshots
set -eu

root_base=$(mktemp -d)
root="${root_base}/test workspace"
mkdir -p "${root}"
cleanup() {
  chmod -R u+w "${root_base}" 2>/dev/null || true
  rm -rf "${root_base}"
}
trap cleanup EXIT HUP INT TERM
script="$(dirname "$0")/../build/agent-mirror.sh"
real_git=$(command -v git)
fixture="${root}/external vault"
vault_git_path=':(glob) dir/library tree'
vault_git_pathspec=":(literal)${vault_git_path}"
vault="${fixture}/${vault_git_path}"
fake_bin="${root}/bin"
mkdir -p "${vault}/public" "${vault}/internal" "${vault}/private" "${fake_bin}"

cat >"${fake_bin}/git" <<'EOF_GIT'
#!/bin/sh
set -eu
archive=false
archive_path=
for argument do
  [ "${argument}" != archive ] || archive=true
  case "${argument}" in
  --output=*) archive_path=${argument#--output=} ;;
  esac
done
"${FAKE_REAL_GIT}" "$@"
if [ -n "${FAKE_GIT_RACE-}" ] && [ "${archive}" = true ]; then
  [ -n "${archive_path}" ] || exit 2
  case "${FAKE_GIT_RACE}" in
  omitted-file)
    tar --delete -f "${archive_path}" 'public/public canary.md'
    ;;
  rewritten-blob)
    race_root=$(mktemp -d "$(dirname "${archive_path}")/race.XXXXXXXX")
    tar -xf "${archive_path}" -C "${race_root}"
    python3 - "${race_root}/public/public canary.md" <<'PY'
from pathlib import Path
import sys

path = Path(sys.argv[1])
content = path.read_bytes()
if b"$Format:%H$" not in content:
  raise SystemExit("synthetic rewrite token is missing")
path.write_bytes(content.replace(b"$Format:%H$", b"REWRITTEN_HASH"))
PY
    tar -cf "${race_root}/replacement.tar" -C "${race_root}" public
    mv "${race_root}/replacement.tar" "${archive_path}"
    rm -rf "${race_root}"
    ;;
  *)
    printf 'Unknown synthetic Git archive race: %s\n' "${FAKE_GIT_RACE}" >&2
    exit 2
    ;;
  esac
fi
EOF_GIT

cat >"${fake_bin}/bwrap" <<'EOF_BWRAP'
#!/bin/sh
set -eu
while [ "$#" -gt 0 ]; do
  case $1 in
  --ro-bind | --bind)
    printf '%s %s %s\n' "$1" "$2" "$3" >>"${FAKE_BWRAP_LOG}"
    shift 3
    ;;
  --tmpfs)
    printf '%s %s\n' "$1" "$2" >>"${FAKE_BWRAP_LOG}"
    shift 2
    ;;
  --setenv)
    name=$2
    value=$3
    case ${name} in
    HOME) HOME=${value}; export HOME ;;
    BASIC_MEMORY_CONFIG_DIR) BASIC_MEMORY_CONFIG_DIR=${value}; export BASIC_MEMORY_CONFIG_DIR ;;
    XDG_CACHE_HOME) XDG_CACHE_HOME=${value}; export XDG_CACHE_HOME ;;
    FASTEMBED_CACHE_PATH) FASTEMBED_CACHE_PATH=${value}; export FASTEMBED_CACHE_PATH ;;
    TMPDIR) TMPDIR=${value}; export TMPDIR ;;
    *) ;;
    esac
    shift 3
    ;;
  --proc | --dev | --chdir)
    shift 2
    ;;
  --clearenv | --unshare-pid | --die-with-parent | --new-session | --unshare-net)
    printf '%s\n' "$1" >>"${FAKE_BWRAP_LOG}"
    shift
    ;;
  *)
    command=$1
    shift
    exec "${command}" "$@"
    ;;
  esac
done
printf '%s\n' 'Synthetic bubblewrap expected a command' >&2
exit 1
EOF_BWRAP

cat >"${fake_bin}/basic-memory" <<'EOF_MEMORY'
#!/bin/sh
set -eu
if [ "${1-}" = project ] && [ "${2-}" = add ]; then
  library=$4
  printf '%s\n' "${BASIC_MEMORY_CONFIG_DIR}" >>"${FAKE_CONFIG_LOG}"
  printf '%s\n' "${library}" >>"${FAKE_MIRROR_LOG}"
  [ -f "${library}/public/public canary.md" ] || {
    printf '%s\n' 'Synthetic mirror is missing its committed public entry' >&2
    exit 1
  }
  [ ! -f "${library}/public/untracked-public.md" ] || {
    printf '%s\n' 'Synthetic mirror included an untracked public entry' >&2
    exit 1
  }
  if [ "${FAKE_EXPECT_PUBLIC_ONLY}" = true ]; then
    [ ! -e "${library}/internal" ] && [ ! -e "${library}/private" ] || {
      printf '%s\n' 'Public-only mirror included a non-public directory' >&2
      exit 1
    }
    [ "$(python3 -c 'import os, sys; print(sum(len(files) for _, _, files in os.walk(sys.argv[1])))' "${library}")" -eq 3 ] || {
      printf '%s\n' 'Public-only mirror included unexpected files' >&2
      exit 1
    }
    if rg -l 'SOT_PRIVATE_CANARY|SOT_INTERNAL_CANARY' "${library}" >/dev/null; then
      printf '%s\n' 'Public-only mirror included a private marker' >&2
      exit 1
    fi
  else
    [ -f "${library}/internal/internal-canary.md" ] && [ -f "${library}/private/private-canary.md" ] || {
      printf '%s\n' 'Default mirror did not include the committed full vault' >&2
      exit 1
    }
    [ "$(python3 -c 'import os, sys; print(sum(len(files) for _, _, files in os.walk(sys.argv[1])))' "${library}")" -eq 5 ] || {
      printf '%s\n' 'Default mirror included unexpected files' >&2
      exit 1
    }
  fi
  if [ "${FAKE_ADD_EXTRA:-false}" = true ] && [ "${BASIC_MEMORY_CONFIG_DIR##*/}" = prep-config ]; then
    printf '%s\n' 'unexpected file' >"${library}/public/extra.md"
  fi
fi
EOF_MEMORY
chmod 0700 "${fake_bin}/git" "${fake_bin}/bwrap" "${fake_bin}/basic-memory"

write_entry() {
  path=$1
  marker=$2
  case ${path} in
  *.md | *.MARKDOWN)
    name=$(basename -- "${path%.*}")
    slug=$(printf '%s' "${name}" | tr '[:upper:] ' '[:lower:]-' | tr -cd 'a-z0-9-')
    printf '%s\n' '---' "permalink: synthetic/${slug}" '---' '' "${marker}" >"${path}"
    ;;
  *) printf '%s\n' "${marker}" >"${path}" ;;
  esac
}

count_files() {
  python3 -c 'import os, sys; print(sum(len(files) for _, _, files in os.walk(sys.argv[1])))' "$1"
}

git -C "${fixture}" init -q
write_entry "${vault}/public/public canary.md" "SOT_PUBLIC_CANARY \$Format:%H\$"
write_entry "${vault}/internal/internal-canary.md" SOT_INTERNAL_CANARY
write_entry "${vault}/private/private-canary.md" SOT_PRIVATE_CANARY
newline=$(printf '\n')
write_entry "${vault}/public/line${newline}break.md" SOT_NEWLINE_CANARY
printf '\n' >"${vault}/public/.gitattributes"
git -C "${fixture}" add "${vault_git_pathspec}"
git -C "${fixture}" -c user.name='SOT Mirror Test' -c user.email='mirror@example.invalid' commit -qm 'Add synthetic full vault'
write_entry "${vault}/public/untracked-public.md" SOT_UNTRACKED_PUBLIC
git -C "${fixture}" status --porcelain --untracked-files=all >"${root}/status-before"

export PATH="${fake_bin}:${PATH}"
export FAKE_BWRAP_LOG="${root}/bwrap.log"
export FAKE_CONFIG_LOG="${root}/config-paths"
export FAKE_MIRROR_LOG="${root}/mirror-paths"
export FAKE_REAL_GIT="${real_git}"

run_mirror() {
  mode=$1
  output_parent=$2
  mkdir -p "${output_parent}"
  : >"${FAKE_BWRAP_LOG}"
  : >"${FAKE_CONFIG_LOG}"
  : >"${FAKE_MIRROR_LOG}"
  if [ "${mode}" = public ]; then
    if FAKE_EXPECT_PUBLIC_ONLY=true SOT_VAULT_ROOT="${vault}" \
      sh "${script}" --public-only "${output_parent}" "${fake_bin}/basic-memory" >"${root}/output" 2>&1; then
      :
    else
      cat "${root}/output" >&2
      exit 1
    fi
    rg -F 'Visibility: public only' "${root}/output" >/dev/null
  else
    if FAKE_EXPECT_PUBLIC_ONLY=false SOT_VAULT_ROOT="${vault}" \
      sh "${script}" "${output_parent}" "${fake_bin}/basic-memory" >"${root}/output" 2>&1; then
      :
    else
      cat "${root}/output" >&2
      exit 1
    fi
    rg -F 'Visibility: full selected vault' "${root}/output" >/dev/null
  fi

  mirror_library=$(awk '/^Snapshot: / {sub(/^Snapshot: /, ""); print; exit}' "${root}/output")
  source_library=$(awk '/^Pristine source snapshot: / {sub(/^Pristine source snapshot: /, ""); print; exit}' "${root}/output")
  [ -n "${mirror_library}" ] && [ -n "${source_library}" ]
  case "${mirror_library}/" in "${output_parent}/"*) ;; *) exit 1 ;; esac
  case "${source_library}/" in "${output_parent}/"*) ;; *) exit 1 ;; esac
  config_count=$(wc -l <"${FAKE_CONFIG_LOG}")
  [ "${config_count}" -eq 2 ]
  prep_config=$(awk 'NR == 1 {print; exit}' "${FAKE_CONFIG_LOG}")
  serve_config=$(awk 'NR == 2 {print; exit}' "${FAKE_CONFIG_LOG}")
  [ "${prep_config}" != "${serve_config}" ]
  case "${prep_config}" in */prep-config) ;; *) exit 1 ;; esac
  case "${serve_config}" in */serve-config) ;; *) exit 1 ;; esac
  rg -F -- '--unshare-net' "${FAKE_BWRAP_LOG}" >/dev/null
  mirror_count=$(wc -l <"${FAKE_MIRROR_LOG}")
  [ "${mirror_count}" -eq 2 ]
  if [ "${mode}" = public ]; then
    [ -f "${mirror_library}/public/public canary.md" ]
    [ -f "${source_library}/public/public canary.md" ]
    [ ! -e "${mirror_library}/private" ] && [ ! -e "${source_library}/private" ]
    file_count=$(count_files "${mirror_library}")
    [ "${file_count}" -eq 3 ]
    source_file_count=$(count_files "${source_library}")
    [ "${source_file_count}" -eq 3 ]
    if rg -l 'SOT_PRIVATE_CANARY|SOT_INTERNAL_CANARY' "${output_parent}" >/dev/null; then
      printf '%s\n' 'Public-only run directory contains a private marker' >&2
      exit 1
    fi
  else
    [ -f "${mirror_library}/internal/internal-canary.md" ]
    [ -f "${mirror_library}/private/private-canary.md" ]
    file_count=$(count_files "${mirror_library}")
    [ "${file_count}" -eq 5 ]
  fi
}

run_mirror full "${root}/output-full"
run_mirror public "${root}/output-public"

mkdir -p "${root}/output-prepared-extra"
: >"${FAKE_CONFIG_LOG}"
if FAKE_EXPECT_PUBLIC_ONLY=true FAKE_ADD_EXTRA=true SOT_VAULT_ROOT="${vault}" \
  sh "${script}" --public-only "${root}/output-prepared-extra" "${fake_bin}/basic-memory" >"${root}/extra-output" 2>&1; then
  printf '%s\n' 'Expected prepared mirror shape verification to fail' >&2
  exit 1
fi
rg -F 'prepared mirror paths and entry types differ' "${root}/extra-output" >/dev/null
extra_config_count=$(wc -l <"${FAKE_CONFIG_LOG}")
[ "${extra_config_count}" -eq 1 ]

# A Git replace ref cannot substitute another commit or its public blob into
# the snapshot selected by --public-only.
original_commit=$(git -C "${fixture}" rev-parse HEAD)
write_entry "${vault}/public/public canary.md" SOT_REPLACEMENT_CANARY
git -C "${fixture}" add "${vault_git_pathspec}/public/public canary.md"
git -C "${fixture}" -c user.name='SOT Mirror Test' -c user.email=mirror@example.invalid commit -qm 'Synthetic replacement target'
replacement_commit=$(git -C "${fixture}" rev-parse HEAD)
git -C "${fixture}" reset --hard "${original_commit}" >/dev/null
git -C "${fixture}" replace "${original_commit}" "${replacement_commit}"
run_mirror public "${root}/output-public-replace-ref"
rg -F "Source commit: ${original_commit}" "${root}/output" >/dev/null
printf '%s\n' '---' 'permalink: synthetic/public-canary' '---' '' "SOT_PUBLIC_CANARY \$Format:%H\$" >"${root}/expected-public-canary"
cmp "${root}/expected-public-canary" "${source_library}/public/public canary.md"
cmp "${root}/expected-public-canary" "${mirror_library}/public/public canary.md"
git -C "${fixture}" replace -d "${original_commit}" >/dev/null

# The default mode continues to reject symlinks anywhere in the selected vault.
ln -s "../public/public canary.md" "${vault}/private/private-link.md"
git -C "${fixture}" add "${vault_git_pathspec}/private/private-link.md"
git -C "${fixture}" -c user.name='SOT Mirror Test' -c user.email='mirror@example.invalid' commit -qm 'Add private synthetic link'
mkdir -p "${root}/output-reject-full"
if FAKE_EXPECT_PUBLIC_ONLY=false SOT_VAULT_ROOT="${vault}" \
  sh "${script}" "${root}/output-reject-full" "${fake_bin}/basic-memory" >"${root}/reject-full" 2>&1; then
  printf '%s\n' 'Expected default mode to reject the committed private symlink' >&2
  exit 1
fi
rg -F 'tracked symlinks exist in the vault' "${root}/reject-full" >/dev/null

# Public-only mode ignores non-public symlinks but rejects public symlinks.
run_mirror public "${root}/output-public-with-private-link"
ln -s ../private/private-canary.md "${vault}/public/leak.md"
git -C "${fixture}" add "${vault_git_pathspec}/public/leak.md"
git -C "${fixture}" -c user.name='SOT Mirror Test' -c user.email='mirror@example.invalid' commit -qm 'Add public synthetic link'
mkdir -p "${root}/output-reject-public-link"
if FAKE_EXPECT_PUBLIC_ONLY=true SOT_VAULT_ROOT="${vault}" \
  sh "${script}" --public-only "${root}/output-reject-public-link" "${fake_bin}/basic-memory" >"${root}/reject-public-link" 2>&1; then
  printf '%s\n' 'Expected public-only mode to reject a symlink in public/' >&2
  exit 1
fi
rg -F 'tracked symlinks exist in the committed public/ tree' "${root}/reject-public-link" >/dev/null
git -C "${fixture}" rm -q "${vault_git_pathspec}/public/leak.md"
git -C "${fixture}" -c user.name='SOT Mirror Test' -c user.email=mirror@example.invalid commit -qm 'Remove public synthetic link'

# Pinned committed attributes are checked; working-tree changes do not change the archive.
printf '%s\n' '# synthetic neutral attributes' >"${vault}/public/.gitattributes"
git -C "${fixture}" add "${vault_git_pathspec}/public/.gitattributes"
git -C "${fixture}" -c user.name='SOT Mirror Test' -c user.email='mirror@example.invalid' commit -qm 'Add synthetic public attributes file'
printf '"public canary.md" export-ignore\n' >"${vault}/public/.gitattributes"
run_mirror public "${root}/output-public-working-tree-attributes"

# Committed export attributes must not rewrite or omit public source bytes.
printf '"public canary.md" export-ignore\n' >"${vault}/public/.gitattributes"
git -C "${fixture}" add "${vault_git_pathspec}/public/.gitattributes"
git -C "${fixture}" -c user.name='SOT Mirror Test' -c user.email='mirror@example.invalid' commit -qm 'Add committed export-ignore rule'
mkdir -p "${root}/output-reject-public-export-ignore"
if FAKE_EXPECT_PUBLIC_ONLY=true SOT_VAULT_ROOT="${vault}" \
  sh "${script}" --public-only "${root}/output-reject-public-export-ignore" "${fake_bin}/basic-memory" \
  >"${root}/reject-public-export-ignore" 2>&1; then
  printf '%s\n' 'Expected public-only mode to reject export-ignore' >&2
  exit 1
fi
rg -F 'export-ignore or export-subst affects the committed public tree' "${root}/reject-public-export-ignore" >/dev/null

printf '"public canary.md" export-subst\n' >"${vault}/public/.gitattributes"
git -C "${fixture}" add "${vault_git_pathspec}/public/.gitattributes"
git -C "${fixture}" -c user.name='SOT Mirror Test' -c user.email='mirror@example.invalid' commit -qm 'Add committed export-subst rule'
mkdir -p "${root}/output-reject-public-export-subst"
if FAKE_EXPECT_PUBLIC_ONLY=true SOT_VAULT_ROOT="${vault}" \
  sh "${script}" --public-only "${root}/output-reject-public-export-subst" "${fake_bin}/basic-memory" \
  >"${root}/reject-public-export-subst" 2>&1; then
  printf '%s\n' 'Expected public-only mode to reject export-subst' >&2
  exit 1
fi
rg -F 'export-ignore or export-subst affects the committed public tree' "${root}/reject-public-export-subst" >/dev/null

# Repository-local info attributes are higher precedence than the committed tree and must also fail closed.
printf '"%s" export-ignore\n' "${vault_git_path}/public/public canary.md" >"${fixture}/.git/info/attributes"
printf '\n' >"${vault}/public/.gitattributes"
git -C "${fixture}" add "${vault_git_pathspec}/public/.gitattributes"
git -C "${fixture}" -c user.name='SOT Mirror Test' -c user.email='mirror@example.invalid' commit -qm 'Clear committed public export attributes'
mkdir -p "${root}/output-reject-public-info-attributes"
if FAKE_EXPECT_PUBLIC_ONLY=true SOT_VAULT_ROOT="${vault}" \
  sh "${script}" --public-only "${root}/output-reject-public-info-attributes" "${fake_bin}/basic-memory" \
  >"${root}/reject-public-info-attributes" 2>&1; then
  printf '%s\n' 'Expected public-only mode to reject an effective info attribute' >&2
  exit 1
fi
rg -F 'export-ignore or export-subst affects the committed public tree' "${root}/reject-public-info-attributes" >/dev/null

# A global core.attributesFile override is also effective and must fail closed.
: >"${fixture}/.git/info/attributes"
printf '"%s" export-subst\n' "${vault_git_path}/public/public canary.md" >"${root}/global attributes"
printf '[core]\n  attributesFile = %s\n' "${root}/global attributes" >"${root}/git global config"
mkdir -p "${root}/output-reject-public-global-attributes"
if FAKE_EXPECT_PUBLIC_ONLY=true GIT_CONFIG_GLOBAL="${root}/git global config" SOT_VAULT_ROOT="${vault}" \
  sh "${script}" --public-only "${root}/output-reject-public-global-attributes" "${fake_bin}/basic-memory" \
  >"${root}/reject-public-global-attributes" 2>&1; then
  printf '%s\n' 'Expected public-only mode to reject a global attributes override' >&2
  exit 1
fi
rg -F 'export-ignore or export-subst affects the committed public tree' "${root}/reject-public-global-attributes" >/dev/null

# Mutate the archive after Git writes it. The verifier must reject both an
# omitted entry and rewritten source bytes before Basic Memory starts.
for race in omitted-file rewritten-blob; do
  : >"${FAKE_MIRROR_LOG}"
  : >"${FAKE_CONFIG_LOG}"
  mkdir -p "${root}/output-reject-public-race-${race}"
  if FAKE_EXPECT_PUBLIC_ONLY=true FAKE_GIT_RACE="${race}" SOT_VAULT_ROOT="${vault}" \
    sh "${script}" --public-only "${root}/output-reject-public-race-${race}" "${fake_bin}/basic-memory" \
    >"${root}/reject-public-race-${race}" 2>&1; then
    printf 'Expected the post-extraction verifier to reject the %s archive race\n' "${race}" >&2
    exit 1
  fi
  if ! rg -F 'public archive verification failed' "${root}/reject-public-race-${race}" >/dev/null; then
    cat "${root}/reject-public-race-${race}" >&2
    exit 1
  fi
  if rg -F 'MCP launcher:' "${root}/reject-public-race-${race}" >/dev/null; then
    printf 'The %s archive race reached launcher output before verification\n' "${race}" >&2
    exit 1
  fi
  [ ! -s "${FAKE_MIRROR_LOG}" ]
  [ ! -s "${FAKE_CONFIG_LOG}" ]
done

# A public-only archive must not omit gitlinks that Git archives skip.
submodule="${vault}/public/submodule"
mkdir -p "${submodule}"
git -C "${submodule}" init -q
write_entry "${submodule}/fixture.md" SOT_SUBMODULE_CANARY
git -C "${submodule}" add fixture.md
git -C "${submodule}" -c user.name='SOT Mirror Test' -c user.email=mirror@example.invalid commit -qm 'Add synthetic submodule content'
submodule_commit=$(git -C "${submodule}" rev-parse HEAD)
git -C "${fixture}" update-index --add --cacheinfo 160000 "${submodule_commit}" "${vault_git_path}/public/submodule"
git -C "${fixture}" -c user.name='SOT Mirror Test' -c user.email='mirror@example.invalid' commit -qm 'Add synthetic public gitlink'
mkdir -p "${root}/output-reject-public-gitlink"
if FAKE_EXPECT_PUBLIC_ONLY=true SOT_VAULT_ROOT="${vault}" \
  sh "${script}" --public-only "${root}/output-reject-public-gitlink" "${fake_bin}/basic-memory" >"${root}/reject-public-gitlink" 2>&1; then
  printf '%s\n' 'Expected public-only mode to reject a committed gitlink' >&2
  exit 1
fi
rg -F 'tracked gitlinks exist in the committed public/ tree' "${root}/reject-public-gitlink" >/dev/null

git -C "${fixture}" status --porcelain --untracked-files=all >"${root}/status-after"
cmp "${root}/status-before" "${root}/status-after"
printf '%s\n' 'standalone agent mirror modes: passed'
