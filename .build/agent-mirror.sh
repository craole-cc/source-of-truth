#!/bin/sh
#DOC Prepare a read-only Basic Memory mirror of the committed vault.

set -eu

usage() {
  printf 'Usage: %s EXISTING_PARENT BASIC_MEMORY_COMMAND [MODEL_CACHE_SEED_DIR]\n' "$0" >&2
  printf '  EXISTING_PARENT must be outside the source-of-truth checkout.\n' >&2
  printf '  BASIC_MEMORY_COMMAND is an installed executable path or command name.\n' >&2
  exit 2
}

[ "$#" -ge 2 ] && [ "$#" -le 3 ] || usage

parent_arg=$1
bm_arg=$2
cache_seed_arg=${3-}

[ -d "${parent_arg}" ] || {
  printf 'Error: parent directory does not exist: %s\n' "${parent_arg}" >&2
  exit 2
}
parent=$(CDPATH='' cd -- "${parent_arg}" && pwd -P)
if [ -n "${cache_seed_arg}" ]; then
  [ -d "${cache_seed_arg}" ] || {
    printf 'Error: model cache seed directory does not exist: %s\n' "${cache_seed_arg}" >&2
    exit 2
  }
  cache_seed=$(CDPATH='' cd -- "${cache_seed_arg}" && pwd -P)
else
  cache_seed=
fi

script_dir=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd -P)
repo=$(CDPATH='' cd -- "${script_dir}/.." && pwd -P)
case "${parent}/" in
"${repo}/" | "${repo}/"*)
  printf 'Error: choose a parent outside the repository: %s\n' "${parent}" >&2
  exit 2
  ;;
*) ;;
esac
case "${cache_seed}/" in
"${repo}/" | "${repo}/"*)
  printf 'Error: model cache seed must be outside the repository: %s\n' "${cache_seed}" >&2
  exit 2
  ;;
*) ;;
esac
if [ -n "${cache_seed}" ]; then
  for path in "${repo}" "${parent}"; do
    case "${path}/" in
    "${cache_seed}/"*)
      printf 'Error: model cache seed must not contain the repository or output directory.\n' >&2
      exit 2
      ;;
    *) ;;
    esac
  done
fi

case "${bm_arg}" in
*/*)
  case "${bm_arg}" in
  /*) bm=${bm_arg} ;;
  *)
    printf 'Error: executable paths must be absolute: %s\n' "${bm_arg}" >&2
    exit 2
    ;;
  esac
  ;;
*) bm=$(command -v "${bm_arg}" 2>/dev/null || true) ;;
esac
[ -n "${bm}" ] && [ -x "${bm}" ] || {
  printf 'Error: Basic Memory executable not found or not executable: %s\n' "${bm_arg}" >&2
  exit 127
}
bwrap=$(command -v bwrap 2>/dev/null || true)
[ -n "${bwrap}" ] && [ -x "${bwrap}" ] || {
  printf 'Error: bubblewrap (bwrap) is required for a kernel read-only serving view.\n' >&2
  exit 127
}
# The generated launcher embeds paths in single-quoted shell words.
for path in "${parent}" "${repo}" "${bm}" "${bwrap}" "${cache_seed}"; do
  case "${path}" in
  *"'"*)
    printf 'Error: paths containing apostrophes are not supported: %s\n' "${path}" >&2
    exit 2
    ;;
  *) ;;
  esac
done

# Pin one immutable source revision for the preflight and archive.
snapshot=$(git -C "${repo}" rev-parse HEAD)

# Refuse archive symlinks: the mirror must contain only regular files and
# directories so an indexed path cannot escape the external run directory.
if git -C "${repo}" ls-tree -r "${snapshot}" library | awk '$1 == "120000" { found = 1 } END { exit !found }'; then
  printf 'Error: tracked symlinks exist under library; refusing to create mirror.\n' >&2
  exit 1
fi

umask 077
run_root=$(mktemp -d "${parent}/source-of-truth-memory.XXXXXXXX")
mirror=${run_root}/mirror
prep_home=${run_root}/prep-home
serve_home=${run_root}/serve-home
prep_config=${run_root}/prep-config
serve_config=${run_root}/serve-config
model_cache=${run_root}/model-cache
mkdir -p "${mirror}" "${prep_home}" "${serve_home}" "${prep_config}" "${serve_config}" \
  "${run_root}/prep-cache" "${run_root}/serve-cache" "${model_cache}" "${run_root}/tmp"
printf '%s\n' "${snapshot}" >"${run_root}/snapshot.commit"
if [ -n "${cache_seed}" ]; then
  if ! find "${cache_seed}" -type l -exec sh -ec '
        seed=$1
        shift
        for link do
            target=$(realpath -e -- "$link") || exit 1
            case "$target" in "$seed"/*) ;; *) exit 1 ;; esac
        done
    ' sh "${cache_seed}" {} +; then
    printf 'Error: model cache seed has a broken link or a link outside the seed.\n' >&2
    exit 1
  fi
  cp -RL "${cache_seed}"/. "${model_cache}"/
fi

git -C "${repo}" archive --format=tar --output="${run_root}/tmp/library.tar" "${snapshot}" library
tar -xf "${run_root}/tmp/library.tar" -C "${mirror}"
rm "${run_root}/tmp/library.tar"
mirror_library=${mirror}/library

# Preparation can write permalinks to the disposable copy and download the
# embedding model. The checkout stays hidden even during this writable phase.
prepare_basic_memory() {
  phase=$1
  shift
  "${bwrap}" \
    --ro-bind / / \
    --tmpfs "${repo}" \
    --bind "${run_root}" "${run_root}" \
    --unshare-pid \
    --die-with-parent \
    --new-session \
    --proc /proc \
    --dev /dev \
    --chdir "${run_root}" \
    --clearenv \
    --setenv PATH /run/current-system/sw/bin:/usr/bin:/bin \
    --setenv HOME "${run_root}/${phase}-home" \
    --setenv BASIC_MEMORY_CONFIG_DIR "${run_root}/${phase}-config" \
    --setenv BASIC_MEMORY_FORCE_LOCAL true \
    --setenv BASIC_MEMORY_CLOUD_MODE 0 \
    --setenv BASIC_MEMORY_AUTO_UPDATE false \
    --setenv XDG_CACHE_HOME "${run_root}/${phase}-cache" \
    --setenv FASTEMBED_CACHE_PATH "${model_cache}" \
    --setenv TMPDIR "${run_root}/tmp" \
    "${bm}" "$@"
}

prepare_basic_memory prep config set auto_update false
prepare_basic_memory prep config set index_changes false
prepare_basic_memory prep project add sot-fixtures "${mirror_library}" --local
prepare_basic_memory serve config set auto_update false
prepare_basic_memory serve config set index_changes false

# Freeze the source snapshot before a fresh database observes it. chmod is a
# guard against accidental writes by ordinary processes, not a security boundary
# against the owning user or root.
find "${mirror}" -type f -exec chmod 0444 {} \;
find "${mirror}" -type d -exec chmod 0555 {} \;

# Stage 2 creates an independent serving DB and indexes the frozen mirror.
# The repository is hidden inside the sandbox; only external state paths are
# writable, and the snapshot is mounted read-only even if chmod is bypassed.
"${bwrap}" \
  --ro-bind / / \
  --tmpfs "${repo}" \
  --ro-bind "${mirror_library}" "${mirror_library}" \
  --bind "${serve_home}" "${serve_home}" \
  --bind "${serve_config}" "${serve_config}" \
  --bind "${run_root}/serve-cache" "${run_root}/serve-cache" \
  --bind "${model_cache}" "${model_cache}" \
  --bind "${run_root}/tmp" "${run_root}/tmp" \
  --unshare-pid \
  --die-with-parent \
  --new-session \
  --proc /proc \
  --dev /dev \
  --unshare-net \
  --chdir "${run_root}" \
  --clearenv \
  --setenv PATH /run/current-system/sw/bin:/usr/bin:/bin \
  --setenv HOME "${serve_home}" \
  --setenv BASIC_MEMORY_CONFIG_DIR "${serve_config}" \
  --setenv BASIC_MEMORY_CLOUD_MODE 0 \
  --setenv BASIC_MEMORY_FORCE_LOCAL true \
  --setenv BASIC_MEMORY_AUTO_UPDATE false \
  --setenv XDG_CACHE_HOME "${run_root}/serve-cache" \
  --setenv FASTEMBED_CACHE_PATH "${model_cache}" \
  --setenv HF_HUB_OFFLINE 1 \
  --setenv TMPDIR "${run_root}/tmp" \
  "${bm}" project add sot-fixtures "${mirror_library}" --local

# Persist a launcher for later MCP use. It reconstructs the same filesystem
# boundary and starts the fixed stdio/project MCP entry point.
launcher=${run_root}/serve-mcp.sh
cat >"${launcher}" <<EOF
#!/bin/sh
set -eu
exec '${bwrap}' \\
    --ro-bind / / \\
    --tmpfs '${repo}' \\
    --ro-bind '${mirror_library}' '${mirror_library}' \\
    --bind '${serve_home}' '${serve_home}' \\
    --bind '${serve_config}' '${serve_config}' \\
    --bind '${run_root}/serve-cache' '${run_root}/serve-cache' \\
    --bind '${model_cache}' '${model_cache}' \\
    --bind '${run_root}/tmp' '${run_root}/tmp' \\
    --unshare-pid \\
    --die-with-parent \\
    --new-session \\
    --proc /proc \\
    --dev /dev \\
    --unshare-net \\
    --chdir '${run_root}' \\
    --clearenv \\
    --setenv PATH /run/current-system/sw/bin:/usr/bin:/bin \\
    --setenv HOME '${serve_home}' \\
    --setenv BASIC_MEMORY_CONFIG_DIR '${serve_config}' \\
    --setenv BASIC_MEMORY_CLOUD_MODE 0 \\
    --setenv BASIC_MEMORY_FORCE_LOCAL true \\
    --setenv BASIC_MEMORY_AUTO_UPDATE false \\
    --setenv XDG_CACHE_HOME '${run_root}/serve-cache' \\
    --setenv FASTEMBED_CACHE_PATH '${model_cache}' \\
    --setenv HF_HUB_OFFLINE 1 \\
    --setenv TMPDIR '${run_root}/tmp' \\
    '${bm}' mcp --transport stdio --project sot-fixtures
EOF
chmod 0700 "${launcher}"

printf '\nRead-only Basic Memory mirror prepared.\n'
printf 'Snapshot: %s\n' "${mirror_library}"
printf 'Source commit: %s\n' "${snapshot}"
printf 'Serving config/database directory: %s\n' "${serve_config}"
printf 'Project: sot-fixtures\n'
printf 'Basic Memory executable: %s\n' "${bm}"
printf 'MCP launcher: %s\n' "${launcher}"
printf 'Run the isolated MCP server with: %s\n' "${launcher}"
printf 'The launcher masks the repository, disables networking, and mounts the mirror read-only.\n'
