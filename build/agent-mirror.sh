#!/bin/sh
#DOC Prepare a read-only Basic Memory mirror of the committed vault.

set -eu

public_only=false
public_manifest=false
config_file=
explicit_vault=
while [ "$#" -gt 0 ]; do
  case $1 in
  --public-only)
    public_only=true
    shift
    ;;
  --public-manifest)
    public_manifest=true
    shift
    ;;
  --config)
    if [ "$#" -lt 2 ] || [ -z "$2" ]; then
      printf '%s\n' 'Error: --config requires a file argument.' >&2
      exit 2
    fi
    config_file=$2
    shift 2
    ;;
  --vault-root)
    if [ "$#" -lt 2 ] || [ -z "$2" ]; then
      printf '%s\n' 'Error: --vault-root requires a directory argument.' >&2
      exit 2
    fi
    explicit_vault=$2
    shift 2
    ;;
  *) break ;;
  esac
done
if [ -n "${config_file}" ] && [ -n "${explicit_vault}" ]; then
  printf '%s\n' 'Error: --config and --vault-root cannot be used together.' >&2
  exit 2
fi
if [ "${public_manifest}" = true ] && [ "${public_only}" != true ]; then
  printf '%s\n' 'Error: --public-manifest requires --public-only.' >&2
  exit 2
fi

# Public snapshots use the explicit repository path, not inherited Git path,
# work-tree, object-store, or namespace overrides. Leave effective user config
# available so export attributes are still checked by the public preflight.
git_public() {
  git_environment_names=$(env | awk -F= '$1 ~ /^GIT_[A-Za-z0-9_]*$/ {print $1}')
  (
    for name in ${git_environment_names}; do
      unset "${name}"
    done
    GIT_NO_REPLACE_OBJECTS=1
    GIT_TERMINAL_PROMPT=0
    GIT_NO_LAZY_FETCH=1
    GIT_ALLOW_PROTOCOL=
    export GIT_NO_REPLACE_OBJECTS GIT_TERMINAL_PROMPT GIT_NO_LAZY_FETCH GIT_ALLOW_PROTOCOL
    git "$@"
  )
}

git_vault() {
  if [ "${public_only}" = true ]; then
    git_public "$@"
  else
    git "$@"
  fi
}

usage() {
  printf 'Usage: %s [--public-only [--public-manifest]] [--config FILE | --vault-root PATH] EXISTING_PARENT BASIC_MEMORY_COMMAND [MODEL_CACHE_SEED_DIR]\n' "$0" >&2
  printf '  EXISTING_PARENT must be separate from the working vault and repository metadata.\n' >&2
  printf '  Vault selection follows the app: SOT_VAULT_ROOT, then the selected config (SOT_CONFIG,\n' >&2
  printf '  SOT_CONFIG_HOME, or the platform config), then <repo>/library. --config and --vault-root\n' >&2
  printf '  select explicitly. The vault must be inside a git repository; a vault nested in a larger\n' >&2
  printf '  repository is archived through its repository-relative path.\n' >&2
  printf '  BASIC_MEMORY_COMMAND is an installed executable path or command name.\n' >&2
  printf '  --public-only archives only committed entries under public/.\n' >&2
  printf '  --public-manifest writes and rechecks a bounded manifest as preparation evidence only.\n' >&2
  printf '  Manifest output requires an ancestry accepted by the verifier; unsupported mount layouts fail closed.\n' >&2
  printf '  Failed opt-in runs retain their private run directory for diagnosis; unchanged manifests are removed.\n' >&2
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
# Resolve through the same Rust configuration code as the application. The
# toolchain lives in this checkout; fall back to the environment only when
# this script has been copied away from the configuration crate.
if [ -n "${explicit_vault}" ]; then
  vault_root_arg=${explicit_vault}
elif [ -x "${script_dir}/toolchain.sh" ] && [ -f "${repo}/configuration/Cargo.toml" ]; then
  if [ -n "${config_file}" ]; then
    vault_root_arg=$(PRJ_ROOT="${repo}" "${script_dir}/toolchain.sh" vault-root "${repo}" "${config_file}") || exit 1
  else
    vault_root_arg=$(PRJ_ROOT="${repo}" "${script_dir}/toolchain.sh" vault-root "${repo}") || exit 1
  fi
elif [ -n "${config_file}" ]; then
  printf '%s\n' 'Error: --config requires build/toolchain.sh from a source-of-truth checkout.' >&2
  exit 2
elif [ -n "${SOT_VAULT_ROOT:-}" ]; then
  vault_root_arg=${SOT_VAULT_ROOT}
else
  vault_root_arg=${repo}/library
fi
[ -d "${vault_root_arg}" ] || {
  printf 'Error: vault directory does not exist: %s\n' "${vault_root_arg}" >&2
  exit 2
}
vault_root=$(CDPATH='' cd -- "${vault_root_arg}" && pwd -P)
# shellcheck disable=SC2310
vault_git=$(git_vault -C "${vault_root}" rev-parse --show-toplevel 2>/dev/null) || {
  printf 'Error: vault is not inside a git repository: %s\n' "${vault_root}" >&2
  exit 2
}
vault_git=$(CDPATH='' cd -- "${vault_git}" && pwd -P)
vault_rel=${vault_root#"${vault_git}"}
vault_rel=${vault_rel#/}
vault_hide=${repo}
case "${vault_git}" in "${repo}" | "${repo}"/*) ;; *) vault_hide=${vault_git} ;; esac
case "${parent}/" in
"${repo}/.git/"*)
  printf 'Error: parent must be outside repository metadata: %s\n' "${parent}" >&2
  exit 2
  ;;
*) ;;
esac
case "${parent}/" in
"${vault_root}/"*)
  printf 'Error: parent must be outside the working vault.\n' >&2
  exit 2
  ;;
*) ;;
esac
case "${vault_root}/" in
"${parent}/"*)
  printf 'Error: parent must not contain the working vault.\n' >&2
  exit 2
  ;;
*) ;;
esac
if [ "${vault_git}" != "${repo}" ]; then
  case "${parent}/" in
  "${vault_git}/" | "${vault_git}/"*)
    printf 'Error: choose a parent outside the vault repository: %s\n' "${parent}" >&2
    exit 2
    ;;
  *) ;;
  esac
  case "${cache_seed}/" in
  "${vault_git}/" | "${vault_git}/"*)
    printf 'Error: model cache seed must be outside the vault repository: %s\n' "${cache_seed}" >&2
    exit 2
    ;;
  *) ;;
  esac
  if [ -n "${cache_seed}" ]; then
    case "${vault_git}/" in
    "${cache_seed}/"*)
      printf 'Error: model cache seed must not contain the vault repository or output directory.\n' >&2
      exit 2
      ;;
    *) ;;
    esac
  fi
fi
case "${cache_seed}/" in
"${repo}/.git/"*)
  printf 'Error: model cache seed must be outside repository metadata: %s\n' "${cache_seed}" >&2
  exit 2
  ;;
*) ;;
esac
if [ -n "${cache_seed}" ]; then
  case "${cache_seed}/" in
  "${vault_root}/"*)
    printf 'Error: model cache seed must be outside the working vault.\n' >&2
    exit 2
    ;;
  *) ;;
  esac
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
if [ "${public_only}" = true ]; then
  if ! python3 -c 'import ruamel.yaml; raise SystemExit(ruamel.yaml.__version__ != "0.19.1")' >/dev/null 2>&1; then
    printf '%s\n' 'Error: public-only Markdown verification needs ruamel.yaml 0.19.1 from the flake Python environment.' >&2
    printf '%s\n' 'Run this helper with: nix develop -c sh build/agent-mirror.sh --public-only ...' >&2
    exit 127
  fi
fi
bwrap=${PRJ_BWRAP:-$(command -v bwrap 2>/dev/null || true)}
[ -n "${bwrap}" ] && [ -x "${bwrap}" ] || {
  printf 'Error: bubblewrap (bwrap) is required for a kernel read-only serving view.\n' >&2
  exit 127
}
# The generated launcher embeds paths in single-quoted shell words.
for path in "${parent}" "${repo}" "${vault_git}" "${vault_root}" "${bm}" "${bwrap}" "${cache_seed}"; do
  case "${path}" in
  *"'"*)
    printf 'Error: paths containing apostrophes are not supported: %s\n' "${path}" >&2
    exit 2
    ;;
  *) ;;
  esac
done

# Pin one immutable source revision for the preflight and archive.
snapshot=$(git_vault -C "${vault_git}" rev-parse HEAD)
if [ -n "${vault_rel}" ]; then
  vault_tree="${snapshot}:${vault_rel}"
else
  vault_tree=${snapshot}
fi
archive_tree=${vault_tree}
if [ "${public_only}" = true ]; then
  if [ -n "${vault_rel}" ]; then
    archive_tree="${snapshot}:${vault_rel}/public"
    archive_attr_path="${vault_rel}/public"
  else
    archive_tree="${snapshot}:public"
    archive_attr_path=public
  fi
  # shellcheck disable=SC2310
  if ! git_vault -C "${vault_git}" cat-file -e "${archive_tree}" 2>/dev/null; then
    printf 'Error: selected vault has no committed public/ directory: %s\n' "${vault_root}" >&2
    exit 1
  fi
fi

# Refuse archive symlinks: the mirror must contain only regular files and
# directories so an indexed path cannot escape the external run directory.
# shellcheck disable=SC2310
if git_vault -C "${vault_git}" ls-tree -r "${archive_tree}" | awk '$1 == "120000" { found = 1 } END { exit !found }'; then
  if [ "${public_only}" = true ]; then
    printf 'Error: tracked symlinks exist in the committed public/ tree; refusing to create mirror.\n' >&2
  else
    printf 'Error: tracked symlinks exist in the vault; refusing to create mirror.\n' >&2
  fi
  exit 1
fi

if [ "${public_only}" = true ]; then
  # shellcheck disable=SC2310
  if git_vault -C "${vault_git}" ls-tree -r "${archive_tree}" | awk '$1 == "160000" { found = 1 } END { exit !found }'; then
    printf 'Error: tracked gitlinks exist in the committed public/ tree; refusing to create mirror.\n' >&2
    exit 1
  fi

  # Read attributes from the pinned commit, not the checkout. Keep info/global
  # attributes active so any effective export transformation fails closed.
  if python3 - "${vault_git}" "${snapshot}" "${archive_attr_path}" <<'PY'
import subprocess
import sys
import os

repository, snapshot, public_path = sys.argv[1:]
literal_path = ":(literal)" + public_path
environment = os.environ.copy()
environment = {name: value for name, value in environment.items() if not name.startswith("GIT_")}
environment.update({
  "GIT_NO_REPLACE_OBJECTS": "1",
  "GIT_TERMINAL_PROMPT": "0",
  "GIT_NO_LAZY_FETCH": "1",
  "GIT_ALLOW_PROTOCOL": "",
})

try:
  paths = subprocess.run(
    ["git", "-C", repository, "ls-tree", "-r", "-t", "-z", "--full-tree", "--name-only", snapshot, "--", literal_path],
    check=True,
    stdout=subprocess.PIPE,
    stderr=subprocess.PIPE,
    env=environment,
  ).stdout.split(b"\0")
  paths = {path for path in paths if path}
  paths.add(os.fsencode(public_path))
  result = subprocess.run(
    ["git", "-C", repository, "check-attr", "--source=" + snapshot, "-z", "--stdin", "export-ignore", "export-subst"],
    check=True,
    input=b"\0".join(sorted(paths)) + (b"\0" if paths else b""),
    stdout=subprocess.PIPE,
    stderr=subprocess.PIPE,
    env=environment,
  ).stdout.split(b"\0")
except (OSError, subprocess.CalledProcessError) as error:
  detail = error.stderr.decode("utf-8", "replace").strip() if isinstance(error, subprocess.CalledProcessError) else str(error)
  print("Could not verify committed public archive attributes: " + detail, file=sys.stderr)
  sys.exit(1)

if result and result[-1] == b"":
  result.pop()
if len(result) % 3:
  print("Git returned malformed NUL-delimited public archive attributes.", file=sys.stderr)
  sys.exit(1)

for _, attribute, value in zip(result[::3], result[1::3], result[2::3]):
  if attribute in (b"export-ignore", b"export-subst") and value not in (b"unset", b"unspecified"):
    print("export-ignore or export-subst affects the committed public tree.", file=sys.stderr)
    sys.exit(2)
PY
  then
    :
  else
    status=$?
    case "${status}" in
    2)
      printf 'Error: export-ignore or export-subst affects the committed public tree; refusing to create mirror.\n' >&2
      ;;
    *)
      printf 'Error: Git could not verify committed public archive attributes; refusing to create mirror.\n' >&2
      ;;
    esac
    exit 1
  fi
fi

umask 077
run_root=$(mktemp -d "${parent}/source-of-truth-memory.XXXXXXXX")
mirror=${run_root}/mirror
source_library=${run_root}/source/library
prep_home=${run_root}/prep-home
serve_home=${run_root}/serve-home
prep_config=${run_root}/prep-config
serve_config=${run_root}/serve-config
model_cache=${run_root}/model-cache
mkdir -p "${mirror}/library" "${source_library}" "${prep_home}" "${serve_home}" "${prep_config}" "${serve_config}" \
  "${run_root}/prep-cache" "${run_root}/serve-cache" "${model_cache}" "${run_root}/tmp"
public_manifest_path=
public_manifest_identity=
public_manifest_fd_open=false
cleanup_public_manifest() {
  status=$?
  if [ "${status}" -ne 0 ] && [ -n "${public_manifest_path}" ] && [ -n "${public_manifest_identity}" ]; then
    current_identity=$(stat -Lc '%d:%i' -- "${public_manifest_path}" 2>/dev/null || true)
    if [ "${current_identity}" = "${public_manifest_identity}" ]; then
      rm -f -- "${public_manifest_path}" 2>/dev/null || true
    fi
  fi
  if [ "${public_manifest_fd_open}" = true ]; then
    exec 9<&-
  fi
  return "${status}"
}
exit_on_public_manifest_signal() {
  signal_status=$1
  trap - HUP INT TERM
  exit "${signal_status}"
}
if [ "${public_manifest}" = true ]; then
  public_manifest_path=${run_root}/public-tree.manifest.json
  trap cleanup_public_manifest EXIT
  trap 'exit_on_public_manifest_signal 129' HUP
  trap 'exit_on_public_manifest_signal 130' INT
  trap 'exit_on_public_manifest_signal 143' TERM
fi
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

if [ "${public_only}" = true ]; then
  git_vault -C "${vault_git}" archive --format=tar --prefix=public/ \
    --output="${run_root}/tmp/library.tar" "${archive_tree}"
else
  git_vault -C "${vault_git}" archive --format=tar \
    --output="${run_root}/tmp/library.tar" "${archive_tree}"
fi
tar -xf "${run_root}/tmp/library.tar" -C "${source_library}"
tar -xf "${run_root}/tmp/library.tar" -C "${mirror}/library"
rm "${run_root}/tmp/library.tar"
mirror_library=${mirror}/library

if [ "${public_only}" = true ]; then
  if [ "${public_manifest}" = true ]; then
    if ! python3 "${script_dir}/verify-public-archive.py" \
      "${vault_git}" "${snapshot}" "${vault_rel:-.}" "${source_library}" "${mirror_library}" \
      --manifest-out "${public_manifest_path}"; then
      printf '%s\n' 'Error: public manifest preparation failed; no public serving process was started.' >&2
      exit 1
    fi
    exec 9<"${public_manifest_path}"
    public_manifest_fd_open=true
    public_manifest_identity=$(stat -Lc '%d:%i' -- "/proc/$$/fd/9")
  else
    python3 "${script_dir}/verify-public-archive.py" \
      "${vault_git}" "${snapshot}" "${vault_rel:-.}" "${source_library}" "${mirror_library}"
  fi
fi

# Keep a pristine copy for byte-exact reads. Basic Memory preparation mutates
# its own project copy (for example, by adding permalinks to Markdown files).
find "${run_root}/source" -type f -exec chmod 0444 {} \;
find "${run_root}/source" -type d -exec chmod 0555 {} \;

# Preparation can write permalinks to the disposable copy and download the
# embedding model. The checkout stays hidden even during this writable phase.
prepare_basic_memory() {
  phase=$1
  shift
  exec 3<"${run_root}" 4<"${run_root}/source"
  "${bwrap}" \
    --ro-bind / / \
    --tmpfs "${repo}" \
    --tmpfs "${vault_hide}" \
    --bind-fd 3 "${run_root}" \
    --ro-bind-fd 4 "${run_root}/source" \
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

if [ "${public_only}" = true ]; then
  if [ "${public_manifest}" = true ]; then
    if ! python3 "${script_dir}/verify-public-archive.py" \
      "${vault_git}" "${snapshot}" "${vault_rel:-.}" "${source_library}" "${mirror_library}" \
      --prepared-shape --verify-manifest "${public_manifest_path}"; then
      printf '%s\n' 'Error: prepared public manifest recheck failed; no public serving process was started.' >&2
      exit 1
    fi
  else
    python3 "${script_dir}/verify-public-archive.py" \
      "${vault_git}" "${snapshot}" "${vault_rel:-.}" "${source_library}" "${mirror_library}" --prepared-shape
  fi
fi

# Freeze the source snapshot before a fresh database observes it. chmod is a
# guard against accidental writes by ordinary processes, not a security boundary
# against the owning user or root.
find "${mirror}" -type f -exec chmod 0444 {} \;
find "${mirror}" -type d -exec chmod 0555 {} \;

# Stage 2 creates an independent serving DB and indexes the frozen mirror.
# The repository is hidden inside the sandbox; only selected state paths are
# writable, and the snapshot is mounted read-only even if chmod is bypassed.
exec 3<"${mirror_library}" 4<"${serve_home}" 5<"${serve_config}" 6<"${run_root}/serve-cache" 7<"${model_cache}" 8<"${run_root}/tmp"
"${bwrap}" \
  --ro-bind / / \
  --tmpfs "${repo}" \
  --tmpfs "${vault_hide}" \
  --ro-bind-fd 3 "${mirror_library}" \
  --bind-fd 4 "${serve_home}" \
  --bind-fd 5 "${serve_config}" \
  --bind-fd 6 "${run_root}/serve-cache" \
  --bind-fd 7 "${model_cache}" \
  --bind-fd 8 "${run_root}/tmp" \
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
exec 3<'${mirror_library}' 4<'${serve_home}' 5<'${serve_config}' 6<'${run_root}/serve-cache' 7<'${model_cache}' 8<'${run_root}/tmp'
exec '${bwrap}' \\
    --ro-bind / / \\
    --tmpfs '${repo}' \\
    --tmpfs '${vault_hide}' \\
    --ro-bind-fd 3 '${mirror_library}' \\
    --bind-fd 4 '${serve_home}' \\
    --bind-fd 5 '${serve_config}' \\
    --bind-fd 6 '${run_root}/serve-cache' \\
    --bind-fd 7 '${model_cache}' \\
    --bind-fd 8 '${run_root}/tmp' \\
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
if [ "${public_only}" = true ]; then
  printf 'Visibility: public only\n'
else
  printf 'Visibility: full selected vault\n'
fi
printf 'Snapshot: %s\n' "${mirror_library}"
printf 'Pristine source snapshot: %s\n' "${source_library}"
printf 'Source commit: %s\n' "${snapshot}"
printf 'Serving config/database directory: %s\n' "${serve_config}"
printf 'Project: sot-fixtures\n'
printf 'Basic Memory executable: %s\n' "${bm}"
printf 'MCP launcher: %s\n' "${launcher}"
printf 'Run the isolated MCP server with: %s\n' "${launcher}"
printf 'The launcher masks the repositories, disables networking, and mounts the mirror read-only.\n'
if [ "${public_manifest}" = true ]; then
  printf 'Public manifest preparation evidence (not durable identity or authorization): %s\n' "${public_manifest_path}"
fi
