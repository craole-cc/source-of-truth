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
staged_race=false
for argument do
  [ "${argument}" != archive ] || archive=true
  [ "${argument}" != mktree ] || staged_race=true
  case "${argument}" in
  --output=*) archive_path=${argument#--output=} ;;
  esac
done
"${FAKE_REAL_GIT}" "$@"
if [ -n "${FAKE_GIT_RACE-}" ] && { [ "${archive}" = true ] || [ "${staged_race}" = true ]; }; then
  if [ "${staged_race}" = true ]; then
    # The public-only flow never archives: race the verifier's tree
    # synthesis so the tamper lands between staging and verification.
    [ -n "${FAKE_TAMPER_PARENT-}" ] || exit 2
    staged_canary=
    for candidate in "${FAKE_TAMPER_PARENT}"/app-memory.*/source/library/public/"public canary.md"; do
      [ -f "${candidate}" ] || continue
      staged_canary=${candidate}
      break
    done
    [ -n "${staged_canary}" ] || exit 2
    case "${FAKE_GIT_RACE}" in
    omitted-file)
      rm -f -- "${staged_canary}"
      ;;
    rewritten-blob)
      printf '\nsynthetic race rewrite\n' >>"${staged_canary}"
      ;;
    *)
      printf 'Unknown synthetic Git archive race: %s\n' "${FAKE_GIT_RACE}" >&2
      exit 2
      ;;
    esac
  else
  [ -n "${archive_path}" ] || exit 2
  case "${FAKE_GIT_RACE}" in
  omitted-file)
    tar --delete -f "${archive_path}" 'public/public canary.md'
    ;;
  rewritten-blob)
    race_root=$(mktemp -d "$(dirname "${archive_path}")/race.XXXXXXXX")
    tar -xf "${archive_path}" -C "${race_root}"
    grep -q -F '$Format:%H$' "${race_root}/public/public canary.md" || {
      printf '%s\n' 'synthetic rewrite token is missing' >&2
      exit 1
    }
    sed -i 's|\$Format:%H\$|REWRITTEN_HASH|g' "${race_root}/public/public canary.md"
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
fi
EOF_GIT

engine_dir=$(CDPATH='' cd "$(dirname "$0")/../controller/engine" && pwd -P)
cargo build --quiet --locked --manifest-path "${engine_dir}/Cargo.toml" --bin public-verifier
cargo build --quiet --locked --manifest-path "$(dirname "$0")/../xtask/Cargo.toml" --bin manifest-tamper
target_dir="${CARGO_TARGET_DIR:-}"
if [ -z "${target_dir}" ]; then
  target_dir=$(cargo metadata --locked --no-deps --format-version 1 --manifest-path "${engine_dir}/Cargo.toml" | grep -m 1 -o '"target_directory":"[^"]*"' | cut -d'"' -f4)
fi
real_verifier="${target_dir}/debug/public-verifier"
manifest_tamper_bin="${target_dir}/debug/manifest-tamper"
cat >"${fake_bin}/public-verifier" <<'EOF_VERIFIER'
#!/bin/sh
set -eu
if [ "${FAKE_FAIL_PUBLIC_MANIFEST-}" = true ]; then
  for argument do
    if [ "${argument}" = --manifest-out ]; then
      printf '%s\n' 'manifest output ancestry crosses a mount boundary' >&2
      exit 64
    fi
  done
fi
exec "${FAKE_REAL_VERIFIER}" "$@"
EOF_VERIFIER

cat >"${fake_bin}/bwrap" <<'EOF_BWRAP'
#!/bin/sh
set -eu
while [ "$#" -gt 0 ]; do
  case $1 in
  --ro-bind | --bind | --ro-bind-fd | --bind-fd)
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
    if [ "${command}" = "${FAKE_BASIC_MEMORY}" ] && [ "${1-}" = mcp ]; then
      printf '%s\n' 'serving MCP process started' >>"${FAKE_SERVE_LOG}"
    fi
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
    [ "$(find "${library}" -type f | wc -l)" -eq 3 ] || {
      printf '%s\n' 'Public-only mirror included unexpected files' >&2
      exit 1
    }
    if rg -l 'APP_PRIVATE_CANARY|APP_INTERNAL_CANARY' "${library}" >/dev/null; then
      printf '%s\n' 'Public-only mirror included a private marker' >&2
      exit 1
    fi
  else
    [ -f "${library}/internal/internal-canary.md" ] && [ -f "${library}/private/private-canary.md" ] || {
      printf '%s\n' 'Default mirror did not include the committed full vault' >&2
      exit 1
    }
    [ "$(find "${library}" -type f | wc -l)" -eq 5 ] || {
      printf '%s\n' 'Default mirror included unexpected files' >&2
      exit 1
    }
  fi
  if [ "${FAKE_ADD_EXTRA:-false}" = true ] && [ "${BASIC_MEMORY_CONFIG_DIR##*/}" = prep-config ]; then
    printf '%s\n' 'unexpected file' >"${library}/public/extra.md"
  fi
  if [ "${FAKE_SIGNAL_PARENT-}" = true ] && [ "${BASIC_MEMORY_CONFIG_DIR##*/}" = prep-config ]; then
    kill -TERM "${PPID}"
    exit 0
  fi
  if [ -n "${FAKE_MANIFEST_MUTATION-}" ] && [ "${BASIC_MEMORY_CONFIG_DIR##*/}" = prep-config ]; then
    manifest="$(dirname -- "${BASIC_MEMORY_CONFIG_DIR}")/public-tree.manifest.json"
    case ${FAKE_MANIFEST_MUTATION} in
    delete)
      rm -f -- "${manifest}"
      ;;
    replace)
      rm -f -- "${manifest}"
      printf '%s\n' 'replacement sentinel' >"${manifest}"
      ;;
    tamper)
      "${MANIFEST_TAMPER_BIN}" "${manifest}"
      ;;
    *)
      printf 'Unknown synthetic manifest mutation: %s\n' "${FAKE_MANIFEST_MUTATION}" >&2
      exit 2
      ;;
    esac
  fi
fi
EOF_MEMORY
chmod 0700 "${fake_bin}/git" "${fake_bin}/public-verifier" "${fake_bin}/bwrap" "${fake_bin}/basic-memory"

write_entry() {
  path=$1
  marker=$2
  case ${path} in
  *.md | *.MARKDOWN)
    name=$(basename -- "${path%.*}")
    slug=$(printf '%s' "${name}" | tr '[:upper:] ' '[:lower:]-' | tr -cd 'a-z0-9-')
    case ${path} in
    */public/*)
      printf '%s\n' '---' "permalink: synthetic/${slug}" "id: synthetic/${slug}" \
        'type: note' 'visibility: public' '---' '' "${marker}" >"${path}"
      ;;
    *)
      printf '%s\n' '---' "permalink: synthetic/${slug}" '---' '' "${marker}" >"${path}"
      ;;
    esac
    ;;
  *) printf '%s\n' "${marker}" >"${path}" ;;
  esac
}

count_files() {
  find "$1" -type f | wc -l
}

git -C "${fixture}" init -q
write_entry "${vault}/public/public canary.md" "APP_PUBLIC_CANARY \$Format:%H\$"
write_entry "${vault}/internal/internal-canary.md" APP_INTERNAL_CANARY
write_entry "${vault}/private/private-canary.md" APP_PRIVATE_CANARY
newline=$(printf '\n')
write_entry "${vault}/public/line${newline}break.md" APP_NEWLINE_CANARY
printf '\n' >"${vault}/public/.gitattributes"
git -C "${fixture}" add "${vault_git_pathspec}"
git -C "${fixture}" -c user.name='Mirror Test' -c user.email='mirror@example.invalid' commit -qm 'Add synthetic full vault'
initial_commit=$(git -C "${fixture}" rev-parse HEAD)
write_entry "${vault}/public/untracked-public.md" APP_UNTRACKED_PUBLIC
git -C "${fixture}" status --porcelain --untracked-files=all >"${root}/status-before"

export PATH="${fake_bin}:${PATH}"
export PRJ_BWRAP="${fake_bin}/bwrap"
export FAKE_BWRAP_LOG="${root}/bwrap.log"
export FAKE_CONFIG_LOG="${root}/config-paths"
export FAKE_MIRROR_LOG="${root}/mirror-paths"
export FAKE_SERVE_LOG="${root}/serve-processes"
export FAKE_BASIC_MEMORY="${fake_bin}/basic-memory"
export FAKE_REAL_GIT="${real_git}"
export FAKE_REAL_VERIFIER="${real_verifier}"
export MANIFEST_TAMPER_BIN="${manifest_tamper_bin}"
export SOT_PUBLIC_VERIFIER="${fake_bin}/public-verifier"

run_mirror() {
  mode=$1
  output_parent=$2
  mkdir -p "${output_parent}"
  : >"${FAKE_BWRAP_LOG}"
  : >"${FAKE_CONFIG_LOG}"
  : >"${FAKE_MIRROR_LOG}"
  if [ "${mode}" = public ] || [ "${mode}" = public-manifest ]; then
    if [ "${mode}" = public-manifest ]; then
      if FAKE_EXPECT_PUBLIC_ONLY=true APP_VAULT_ROOT="${vault}" \
        sh "${script}" --public-only --public-manifest "${output_parent}" "${fake_bin}/basic-memory" >"${root}/output" 2>&1; then
        :
      else
        cat "${root}/output" >&2
        exit 1
      fi
    elif FAKE_EXPECT_PUBLIC_ONLY=true APP_VAULT_ROOT="${vault}" \
      sh "${script}" --public-only "${output_parent}" "${fake_bin}/basic-memory" >"${root}/output" 2>&1; then
      :
    else
      cat "${root}/output" >&2
      exit 1
    fi
    rg -F 'Visibility: public only' "${root}/output" >/dev/null
  else
    if FAKE_EXPECT_PUBLIC_ONLY=false APP_VAULT_ROOT="${vault}" \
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
  if [ "${mode}" = public ] || [ "${mode}" = public-manifest ]; then
    [ -f "${mirror_library}/public/public canary.md" ]
    [ -f "${source_library}/public/public canary.md" ]
    [ ! -e "${mirror_library}/private" ] && [ ! -e "${source_library}/private" ]
    file_count=$(count_files "${mirror_library}")
    [ "${file_count}" -eq 3 ]
    source_file_count=$(count_files "${source_library}")
    [ "${source_file_count}" -eq 3 ]
    if [ "${mode}" = public-manifest ]; then
      manifest_path=${source_library%/source/library}/public-tree.manifest.json
      [ -f "${manifest_path}" ]
      rg -F 'Public manifest preparation evidence (not durable identity or authorization):' "${root}/output" >/dev/null
      manifest_commit=$(sed -n 's|.*"commit":"\([0-9a-f]*\)".*|\1|p' "${manifest_path}")
      [ "${manifest_commit}" = "${initial_commit}" ] || {
        printf '%s\n' 'public manifest did not retain the pinned commit' >&2
        exit 1
      }
      case "$(cat "${manifest_path}")" in
      *"\"vault_path\":\"${vault_git_path}\""*) ;;
      *)
        printf '%s\n' 'public manifest did not retain the explicit vault path' >&2
        exit 1
        ;;
      esac
      found_canary=false
      for encoded_path in $(grep -o '"path_base64":"[^"]*"' "${manifest_path}" | sed 's|"path_base64":"\([^"]*\)"|\1|'); do
        decoded_path=$(printf '%s' "${encoded_path}" | base64 -d)
        [ "${decoded_path}" != 'public canary.md' ] || found_canary=true
        case "${decoded_path}" in
        internal/* | private/*)
          printf '%s\n' 'public manifest described a non-public entry' >&2
          exit 1
          ;;
        esac
      done
      [ "${found_canary}" = true ] || {
        printf '%s\n' 'public manifest did not describe only the pinned public tree' >&2
        exit 1
      }
    fi
    if rg -l 'APP_PRIVATE_CANARY|APP_INTERNAL_CANARY' "${output_parent}" >/dev/null; then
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
run_mirror public-manifest "${root}/output-public-manifest"

# Vault selection follows the app: APP_CONFIG selects the nested vault,
# APP_VAULT_ROOT wins over config, --config selects explicitly, and a missing
# explicit config fails even when APP_VAULT_ROOT is set.
printf "default = 'external'\n[vaults.external]\npath = '%s'\n" "${vault}" >"${root}/mirror-config.toml"
mkdir -p "${root}/output-config-vault"
: >"${FAKE_CONFIG_LOG}"
: >"${FAKE_MIRROR_LOG}"
if FAKE_EXPECT_PUBLIC_ONLY=true env -u APP_VAULT_ROOT APP_CONFIG="${root}/mirror-config.toml" \
  sh "${script}" --public-only "${root}/output-config-vault" "${fake_bin}/basic-memory" >"${root}/config-output" 2>&1; then
  :
else
  cat "${root}/config-output" >&2
  exit 1
fi
rg -F 'Visibility: public only' "${root}/config-output" >/dev/null
config_mirror_library=$(awk '/^Snapshot: / {sub(/^Snapshot: /, ""); print; exit}' "${root}/config-output")
[ -n "${config_mirror_library}" ] && [ -f "${config_mirror_library}/public/public canary.md" ]
mkdir -p "${root}/output-explicit-config-vault"
if FAKE_EXPECT_PUBLIC_ONLY=true env -u APP_VAULT_ROOT -u APP_CONFIG \
  sh "${script}" --public-only --config "${root}/mirror-config.toml" "${root}/output-explicit-config-vault" "${fake_bin}/basic-memory" >"${root}/explicit-config-output" 2>&1; then
  :
else
  cat "${root}/explicit-config-output" >&2
  exit 1
fi
explicit_config_mirror=$(awk '/^Snapshot: / {sub(/^Snapshot: /, ""); print; exit}' "${root}/explicit-config-output")
[ -n "${explicit_config_mirror}" ] && [ -f "${explicit_config_mirror}/public/public canary.md" ]
mkdir -p "${root}/output-explicit-vault-root"
if env -u APP_VAULT_ROOT APP_CONFIG="${root}/missing-inherited.toml" FAKE_EXPECT_PUBLIC_ONLY=true \
  sh "${script}" --public-only --vault-root "${vault}" "${root}/output-explicit-vault-root" \
  "${fake_bin}/basic-memory" >"${root}/explicit-vault-root-output" 2>&1; then
  :
else
  cat "${root}/explicit-vault-root-output" >&2
  exit 1
fi
rg -F 'Visibility: public only' "${root}/explicit-vault-root-output" >/dev/null
printf "default = 'missing'\n[vaults.missing]\npath = '%s'\n" "${root}/missing-vault" >"${root}/mirror-wrong-config.toml"
mkdir -p "${root}/output-env-over-config"
if FAKE_EXPECT_PUBLIC_ONLY=true APP_VAULT_ROOT="${vault}" APP_CONFIG="${root}/mirror-wrong-config.toml" \
  sh "${script}" --public-only "${root}/output-env-over-config" "${fake_bin}/basic-memory" >"${root}/env-over-config-output" 2>&1; then
  :
else
  cat "${root}/env-over-config-output" >&2
  exit 1
fi
rg -F 'Visibility: public only' "${root}/env-over-config-output" >/dev/null
mkdir -p "${root}/output-missing-config"
if FAKE_EXPECT_PUBLIC_ONLY=true APP_VAULT_ROOT="${vault}" APP_CONFIG="${root}/missing.toml" \
  sh "${script}" --public-only "${root}/output-missing-config" "${fake_bin}/basic-memory" >"${root}/missing-config-output" 2>&1; then
  printf '%s\n' 'Expected a missing config to fail even with APP_VAULT_ROOT' >&2
  exit 1
fi
rg -F 'could not read the vault config' "${root}/missing-config-output" >/dev/null

wrong_git_repo="${root}/wrong-git-environment"
mkdir -p "${root}/output-public-poisoned-git-env" "${wrong_git_repo}"
git -C "${wrong_git_repo}" init -q
if GIT_DIR="${wrong_git_repo}/.git" GIT_WORK_TREE="${wrong_git_repo}" \
  GIT_OBJECT_DIRECTORY="${wrong_git_repo}/.git/objects" \
  GIT_ALTERNATE_OBJECT_DIRECTORIES="${wrong_git_repo}/.git/objects" \
  GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=core.repositoryformatversion GIT_CONFIG_VALUE_0=999 \
  FAKE_EXPECT_PUBLIC_ONLY=true APP_VAULT_ROOT="${vault}" \
  sh "${script}" --public-only --public-manifest "${root}/output-public-poisoned-git-env" \
  "${fake_bin}/basic-memory" >"${root}/poisoned-git-env-output" 2>&1; then
  :
else
  cat "${root}/poisoned-git-env-output" >&2
  exit 1
fi
rg -F "Source commit: ${initial_commit}" "${root}/poisoned-git-env-output" >/dev/null

mkdir -p "${root}/output-manifest-requires-public"
if APP_VAULT_ROOT="${vault}" sh "${script}" --public-manifest "${root}/output-manifest-requires-public" \
  "${fake_bin}/basic-memory" >"${root}/manifest-requires-public" 2>&1; then
  printf '%s\n' 'Expected --public-manifest to require --public-only' >&2
  exit 1
fi
rg -F -- '--public-manifest requires --public-only' "${root}/manifest-requires-public" >/dev/null
unexpected_output=$(find "${root}/output-manifest-requires-public" -mindepth 1 -print -quit)
[ -z "${unexpected_output}" ]
mkdir -p "${root}/output-manifest-mount-failure"
: >"${FAKE_CONFIG_LOG}"
: >"${FAKE_MIRROR_LOG}"
: >"${FAKE_SERVE_LOG}"
if FAKE_EXPECT_PUBLIC_ONLY=true FAKE_FAIL_PUBLIC_MANIFEST=true APP_VAULT_ROOT="${vault}" \
  sh "${script}" --public-only --public-manifest "${root}/output-manifest-mount-failure" \
  "${fake_bin}/basic-memory" >"${root}/manifest-mount-failure" 2>&1; then
  printf '%s\n' 'Expected an unsupported manifest mount boundary to fail closed' >&2
  exit 1
fi
rg -F 'manifest output ancestry crosses a mount boundary' "${root}/manifest-mount-failure" >/dev/null
rg -F 'no public serving process was started' "${root}/manifest-mount-failure" >/dev/null
[ ! -s "${FAKE_CONFIG_LOG}" ] && [ ! -s "${FAKE_MIRROR_LOG}" ] && [ ! -s "${FAKE_SERVE_LOG}" ]
unexpected_manifest=$(find "${root}/output-manifest-mount-failure" -name public-tree.manifest.json -type f -print -quit)
[ -z "${unexpected_manifest}" ]

signal_parent="${root}/output-manifest-signal"
mkdir -p "${signal_parent}"
: >"${FAKE_CONFIG_LOG}"
: >"${FAKE_MIRROR_LOG}"
: >"${FAKE_SERVE_LOG}"
if FAKE_EXPECT_PUBLIC_ONLY=true FAKE_SIGNAL_PARENT=true APP_VAULT_ROOT="${vault}" \
  sh "${script}" --public-only --public-manifest "${signal_parent}" "${fake_bin}/basic-memory" \
  >"${root}/manifest-signal-output" 2>&1; then
  printf '%s\n' 'Expected TERM during preparation to fail' >&2
  exit 1
fi
[ ! -s "${FAKE_SERVE_LOG}" ]
signal_manifest=$(find "${signal_parent}" -name public-tree.manifest.json -type f -print -quit)
[ -z "${signal_manifest}" ]

mkdir -p "${root}/output-prepared-extra"
: >"${FAKE_CONFIG_LOG}"
if FAKE_EXPECT_PUBLIC_ONLY=true FAKE_ADD_EXTRA=true APP_VAULT_ROOT="${vault}" \
  sh "${script}" --public-only --public-manifest "${root}/output-prepared-extra" "${fake_bin}/basic-memory" >"${root}/extra-output" 2>&1; then
  printf '%s\n' 'Expected prepared mirror shape verification to fail' >&2
  exit 1
fi
rg -F 'prepared mirror paths and entry types differ' "${root}/extra-output" >/dev/null
unexpected_manifest=$(find "${root}/output-prepared-extra" -name public-tree.manifest.json -type f -print -quit)
[ -z "${unexpected_manifest}" ]
extra_config_count=$(wc -l <"${FAKE_CONFIG_LOG}")
[ "${extra_config_count}" -eq 1 ]
for mutation in tamper delete replace; do
  output_parent="${root}/output-manifest-${mutation}-failure"
  mkdir -p "${output_parent}"
  : >"${FAKE_CONFIG_LOG}"
  : >"${FAKE_MIRROR_LOG}"
  : >"${FAKE_SERVE_LOG}"
  if FAKE_EXPECT_PUBLIC_ONLY=true FAKE_MANIFEST_MUTATION="${mutation}" APP_VAULT_ROOT="${vault}" \
    sh "${script}" --public-only --public-manifest "${output_parent}" "${fake_bin}/basic-memory" \
    >"${root}/manifest-${mutation}-failure" 2>&1; then
    printf 'Expected prepared public manifest %s to fail verification\n' "${mutation}" >&2
    exit 1
  fi
  rg -F 'prepared public manifest recheck failed' "${root}/manifest-${mutation}-failure" >/dev/null
  if rg -F 'MCP launcher:' "${root}/manifest-${mutation}-failure" >/dev/null; then
    printf 'A %s manifest reached launcher output before verification\n' "${mutation}" >&2
    exit 1
  fi
  [ ! -s "${FAKE_MIRROR_LOG}" ] && [ ! -s "${FAKE_SERVE_LOG}" ]
  if [ "${mutation}" = replace ]; then
    replacement=$(find "${output_parent}" -name public-tree.manifest.json -type f -print -quit)
    [ -n "${replacement}" ]
    replacement_contents=$(cat "${replacement}")
    [ "${replacement_contents}" = 'replacement sentinel' ]
  else
    unexpected_manifest=$(find "${output_parent}" -name public-tree.manifest.json -type f -print -quit)
    [ -z "${unexpected_manifest}" ]
  fi
done

# A Git replace ref cannot substitute another commit or its public blob into
# the snapshot selected by --public-only.
original_commit=$(git -C "${fixture}" rev-parse HEAD)
write_entry "${vault}/public/public canary.md" APP_REPLACEMENT_CANARY
git -C "${fixture}" add "${vault_git_pathspec}/public/public canary.md"
git -C "${fixture}" -c user.name='Mirror Test' -c user.email=mirror@example.invalid commit -qm 'Synthetic replacement target'
replacement_commit=$(git -C "${fixture}" rev-parse HEAD)
git -C "${fixture}" reset --hard "${original_commit}" >/dev/null
git -C "${fixture}" replace "${original_commit}" "${replacement_commit}"
run_mirror public "${root}/output-public-replace-ref"
rg -F "Source commit: ${original_commit}" "${root}/output" >/dev/null
printf '%s\n' '---' 'permalink: synthetic/public-canary' 'id: synthetic/public-canary' \
  'type: note' 'visibility: public' '---' '' "APP_PUBLIC_CANARY \$Format:%H\$" >"${root}/expected-public-canary"
cmp "${root}/expected-public-canary" "${source_library}/public/public canary.md"
cmp "${root}/expected-public-canary" "${mirror_library}/public/public canary.md"
git -C "${fixture}" replace -d "${original_commit}" >/dev/null

# The default mode continues to reject symlinks anywhere in the selected vault.
ln -s "../public/public canary.md" "${vault}/private/private-link.md"
git -C "${fixture}" add "${vault_git_pathspec}/private/private-link.md"
git -C "${fixture}" -c user.name='Mirror Test' -c user.email='mirror@example.invalid' commit -qm 'Add private synthetic link'
mkdir -p "${root}/output-reject-full"
if FAKE_EXPECT_PUBLIC_ONLY=false APP_VAULT_ROOT="${vault}" \
  sh "${script}" "${root}/output-reject-full" "${fake_bin}/basic-memory" >"${root}/reject-full" 2>&1; then
  printf '%s\n' 'Expected default mode to reject the committed private symlink' >&2
  exit 1
fi
rg -F 'tracked symlinks exist in the vault' "${root}/reject-full" >/dev/null

# Public-only mode ignores non-public symlinks but rejects public symlinks.
run_mirror public "${root}/output-public-with-private-link"
ln -s ../private/private-canary.md "${vault}/public/leak.md"
git -C "${fixture}" add "${vault_git_pathspec}/public/leak.md"
git -C "${fixture}" -c user.name='Mirror Test' -c user.email='mirror@example.invalid' commit -qm 'Add public synthetic link'
mkdir -p "${root}/output-reject-public-link"
if FAKE_EXPECT_PUBLIC_ONLY=true APP_VAULT_ROOT="${vault}" \
  sh "${script}" --public-only "${root}/output-reject-public-link" "${fake_bin}/basic-memory" >"${root}/reject-public-link" 2>&1; then
  printf '%s\n' 'Expected public-only mode to reject a symlink in public/' >&2
  exit 1
fi
rg -F 'tracked symlinks exist in the committed public/ tree' "${root}/reject-public-link" >/dev/null
git -C "${fixture}" rm -q "${vault_git_pathspec}/public/leak.md"
git -C "${fixture}" -c user.name='Mirror Test' -c user.email=mirror@example.invalid commit -qm 'Remove public synthetic link'

# Pinned committed attributes are checked; working-tree changes do not change the archive.
printf '%s\n' '# synthetic neutral attributes' >"${vault}/public/.gitattributes"
git -C "${fixture}" add "${vault_git_pathspec}/public/.gitattributes"
git -C "${fixture}" -c user.name='Mirror Test' -c user.email='mirror@example.invalid' commit -qm 'Add synthetic public attributes file'
printf '"public canary.md" export-ignore\n' >"${vault}/public/.gitattributes"
run_mirror public "${root}/output-public-working-tree-attributes"

# Committed export attributes must not rewrite or omit public source bytes.
printf '"public canary.md" export-ignore\n' >"${vault}/public/.gitattributes"
git -C "${fixture}" add "${vault_git_pathspec}/public/.gitattributes"
git -C "${fixture}" -c user.name='Mirror Test' -c user.email='mirror@example.invalid' commit -qm 'Add committed export-ignore rule'
mkdir -p "${root}/output-reject-public-export-ignore"
if FAKE_EXPECT_PUBLIC_ONLY=true APP_VAULT_ROOT="${vault}" \
  sh "${script}" --public-only "${root}/output-reject-public-export-ignore" "${fake_bin}/basic-memory" \
  >"${root}/reject-public-export-ignore" 2>&1; then
  printf '%s\n' 'Expected public-only mode to reject export-ignore' >&2
  exit 1
fi
rg -F 'export-ignore or export-subst affects the committed public tree' "${root}/reject-public-export-ignore" >/dev/null

printf '"public canary.md" export-subst\n' >"${vault}/public/.gitattributes"
git -C "${fixture}" add "${vault_git_pathspec}/public/.gitattributes"
git -C "${fixture}" -c user.name='Mirror Test' -c user.email='mirror@example.invalid' commit -qm 'Add committed export-subst rule'
mkdir -p "${root}/output-reject-public-export-subst"
if FAKE_EXPECT_PUBLIC_ONLY=true APP_VAULT_ROOT="${vault}" \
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
git -C "${fixture}" -c user.name='Mirror Test' -c user.email='mirror@example.invalid' commit -qm 'Clear committed public export attributes'
mkdir -p "${root}/output-reject-public-info-attributes"
if FAKE_EXPECT_PUBLIC_ONLY=true APP_VAULT_ROOT="${vault}" \
  sh "${script}" --public-only "${root}/output-reject-public-info-attributes" "${fake_bin}/basic-memory" \
  >"${root}/reject-public-info-attributes" 2>&1; then
  printf '%s\n' 'Expected public-only mode to reject an effective info attribute' >&2
  exit 1
fi
rg -F 'export-ignore or export-subst affects the committed public tree' "${root}/reject-public-info-attributes" >/dev/null

# A global core.attributesFile override is also effective and must fail closed.
: >"${fixture}/.git/info/attributes"
printf '"%s" export-subst\n' "${vault_git_path}/public/public canary.md" >"${root}/global attributes"
global_home="${root}/global-home"
mkdir -p "${global_home}"
printf '[core]\n  attributesFile = %s\n' "${root}/global attributes" >"${global_home}/.gitconfig"
mkdir -p "${root}/output-reject-public-global-attributes"
# The isolated HOME must not hide the operator's Rust toolchain from the
# projection's cargo invocation (same pass-through as the Python stager).
rustup_home="${HOME}/.rustup"
cargo_home="${HOME}/.cargo"
if FAKE_EXPECT_PUBLIC_ONLY=true HOME="${global_home}" \
  RUSTUP_HOME="${rustup_home}" CARGO_HOME="${cargo_home}" \
  APP_VAULT_ROOT="${vault}" \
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
  if FAKE_EXPECT_PUBLIC_ONLY=true FAKE_GIT_RACE="${race}" \
    FAKE_TAMPER_PARENT="${root}/output-reject-public-race-${race}" \
    APP_VAULT_ROOT="${vault}" \
    sh "${script}" --public-only --public-manifest "${root}/output-reject-public-race-${race}" "${fake_bin}/basic-memory" \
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
write_entry "${submodule}/fixture.md" APP_SUBMODULE_CANARY
git -C "${submodule}" add fixture.md
git -C "${submodule}" -c user.name='Mirror Test' -c user.email=mirror@example.invalid commit -qm 'Add synthetic submodule content'
submodule_commit=$(git -C "${submodule}" rev-parse HEAD)
git -C "${fixture}" update-index --add --cacheinfo 160000 "${submodule_commit}" "${vault_git_path}/public/submodule"
git -C "${fixture}" -c user.name='Mirror Test' -c user.email='mirror@example.invalid' commit -qm 'Add synthetic public gitlink'
mkdir -p "${root}/output-reject-public-gitlink"
if FAKE_EXPECT_PUBLIC_ONLY=true APP_VAULT_ROOT="${vault}" \
  sh "${script}" --public-only "${root}/output-reject-public-gitlink" "${fake_bin}/basic-memory" >"${root}/reject-public-gitlink" 2>&1; then
  printf '%s\n' 'Expected public-only mode to reject a committed gitlink' >&2
  exit 1
fi
rg -F 'tracked gitlinks exist in the committed public/ tree' "${root}/reject-public-gitlink" >/dev/null

git -C "${fixture}" status --porcelain --untracked-files=all >"${root}/status-after"
cmp "${root}/status-before" "${root}/status-after"
printf '%s\n' 'standalone agent mirror modes: passed'
