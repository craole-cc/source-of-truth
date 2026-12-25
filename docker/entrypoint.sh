#!/bin/sh
# shellcheck enable=all

set -eu

main() {
  trap 'cleanup' EXIT HUP INT TERM
  set_defaults
  establish_environment
  execute_process
}

cleanup() {
  status=$?
  trap - EXIT HUP INT TERM
  exit "${status}"
}

set_defaults() {
  : "${APP_VAULT_ROOT:=/notes}"
  : "${APP_VAULT_STATE_DIR:=/state/vault-index}"
  : "${PRJ_CACHE:=/state/cache}"
  : "${NOTEDISCOVERY_PYTHON:=/opt/app/venv/bin/python}"
  vault_is_empty=false
}

migrate_legacy_vault_layout() {
  [ "${APP_VAULT_ROOT}" = /notes ] || return 0
  if [ -L "${APP_VAULT_ROOT}" ]; then
    printf 'Docker: cannot migrate legacy vault: default root %s is a symlink.\n' "${APP_VAULT_ROOT}" >&2
    return 1
  fi

  legacy_vault=${APP_VAULT_ROOT}/library
  marker=${APP_VAULT_ROOT}/.git/app-docker-content-migration
  # Recognize the pre-rebrand migration marker on existing repositories.
  if [ ! -e "${marker}" ] && [ ! -L "${marker}" ] && [ -e "${APP_VAULT_ROOT}/.git/sot-docker-content-migration" ]; then
    marker=${APP_VAULT_ROOT}/.git/sot-docker-content-migration
  fi
  if [ -L "${APP_VAULT_ROOT}/.git" ]; then
    if [ -e "${legacy_vault}" ] || [ -L "${legacy_vault}" ]; then
      printf 'Docker: cannot migrate legacy vault: %s/.git is a symlink.\n' "${APP_VAULT_ROOT}" >&2
      return 1
    fi
    return 0
  fi
  [ -d "${APP_VAULT_ROOT}/.git" ] || return 0

  if [ -e "${marker}" ] || [ -L "${marker}" ]; then
    [ ! -L "${marker}" ] && [ -f "${marker}" ] || {
      printf 'Docker: cannot resume legacy vault migration: marker is not a regular file.\n' >&2
      return 1
    }
    IFS= read -r marker_id < "${marker}" || true
    case ${marker_id} in
    app-docker-content-migration-v1 | source-of-truth-docker-content-migration-v1) ;;
    *)
      printf 'Docker: cannot resume legacy vault migration: marker is invalid.\n' >&2
      return 1
      ;;
    esac
    if ! git -C "${APP_VAULT_ROOT}" rev-parse --verify HEAD >/dev/null 2>&1; then
      printf 'Docker: cannot resume legacy vault migration without an existing Git commit.\n' >&2
      return 1
    fi
  else
    # A root-level public directory identifies the current layout, even when a
    # user also has an unrelated library directory.
    if [ -e "${APP_VAULT_ROOT}/public" ] || [ -L "${APP_VAULT_ROOT}/public" ]; then
      return 0
    fi
    if [ -L "${legacy_vault}" ]; then
      printf 'Docker: cannot migrate legacy vault: %s is a symlink.\n' "${legacy_vault}" >&2
      return 1
    fi
    [ -d "${legacy_vault}" ] || return 0
    [ -d "${legacy_vault}/public" ] || return 0

    for entry in "${APP_VAULT_ROOT}"/* "${APP_VAULT_ROOT}"/.[!.]* "${APP_VAULT_ROOT}"/..?*; do
      [ -e "${entry}" ] || [ -L "${entry}" ] || continue
      name=${entry##*/}
      case "${name}" in
        .git | library) ;;
        *)
          printf 'Docker: cannot migrate legacy vault: unexpected root entry: %s\n' "${entry}" >&2
          return 1
          ;;
      esac
    done

    if find "${legacy_vault}" -type l -print -quit | grep -q .; then
      printf 'Docker: cannot migrate legacy vault containing symlinks.\n' >&2
      return 1
    fi
    if ! git -C "${APP_VAULT_ROOT}" rev-parse --verify HEAD >/dev/null 2>&1; then
      printf 'Docker: cannot migrate legacy vault without an existing Git commit.\n' >&2
      return 1
    fi
    if [ -n "$(git -C "${APP_VAULT_ROOT}" status --porcelain --untracked-files=all --ignored)" ]; then
      printf 'Docker: cannot migrate legacy vault with uncommitted changes; commit or back up the volume first.\n' >&2
      return 1
    fi

    # The line based marker is deliberately limited to ordinary path names.
    for entry in "${legacy_vault}"/* "${legacy_vault}"/.[!.]* "${legacy_vault}"/..?*; do
      [ -e "${entry}" ] || [ -L "${entry}" ] || continue
      name=${entry##*/}
      case "${name}" in
        . | .. | .git | library)
          printf 'Docker: cannot migrate legacy vault: reserved root entry: %s\n' "${name}" >&2
          return 1
          ;;
        *'
'*)
          printf 'Docker: cannot migrate legacy vault: a root entry contains a newline.\n' >&2
          return 1
          ;;
      esac
      destination=${APP_VAULT_ROOT}/${name}
      if [ -e "${destination}" ] || [ -L "${destination}" ]; then
        printf 'Docker: cannot migrate legacy vault: destination already exists: %s\n' "${destination}" >&2
        return 1
      fi
    done
    marker_tmp=${marker}.tmp
    (umask 077; : > "${marker_tmp}")
    printf '%s\n' app-docker-content-migration-v1 > "${marker_tmp}"
    for entry in "${legacy_vault}"/* "${legacy_vault}"/.[!.]* "${legacy_vault}"/..?*; do
      [ -e "${entry}" ] || [ -L "${entry}" ] || continue
      printf '%s\n' "${entry##*/}" >> "${marker_tmp}"
    done
    mv "${marker_tmp}" "${marker}"
  fi

  if find "${APP_VAULT_ROOT}" -mindepth 1 -maxdepth 1 ! -name .git ! -name library -type l -print -quit | grep -q .; then
    printf 'Docker: cannot resume legacy vault migration with a symlink at the root.\n' >&2
    return 1
  fi
  if [ -L "${legacy_vault}" ]; then
    printf 'Docker: cannot resume legacy vault migration: %s is a symlink.\n' "${legacy_vault}" >&2
    return 1
  fi
  for entry in "${APP_VAULT_ROOT}"/* "${APP_VAULT_ROOT}"/.[!.]* "${APP_VAULT_ROOT}"/..?*; do
    [ -e "${entry}" ] || [ -L "${entry}" ] || continue
    name=${entry##*/}
    case "${name}" in
      .git | library) continue ;;
    esac
    if ! tail -n +2 "${marker}" | grep -F -x -q -- "${name}"; then
      printf 'Docker: cannot resume legacy vault migration: unexpected root entry: %s\n' "${entry}" >&2
      return 1
    fi
  done

  # Resume only children recorded before the first move. A destination already
  # present alongside its source is ambiguous and stops without overwriting.
  tail -n +2 "${marker}" | while IFS= read -r name; do
    [ -n "${name}" ] || continue
    case "${name}" in
      */* | . | .. | .git | library)
        printf 'Docker: cannot resume legacy vault migration: invalid marker entry.\n' >&2
        exit 1
        ;;
    esac
    source=${legacy_vault}/${name}
    destination=${APP_VAULT_ROOT}/${name}
    source_exists=false
    destination_exists=false
    if [ -e "${source}" ] || [ -L "${source}" ]; then
      source_exists=true
    fi
    if [ -e "${destination}" ] || [ -L "${destination}" ]; then
      destination_exists=true
    fi
    if [ "${source_exists}" = true ] && [ "${destination_exists}" = true ]; then
      printf 'Docker: cannot resume legacy vault migration: source and destination both exist for %s.\n' "${name}" >&2
      exit 1
    fi
    if [ "${source_exists}" = true ] && find "${source}" -type l -print -quit | grep -q .; then
      printf 'Docker: cannot resume legacy vault migration: source contains symlinks: %s.\n' "${name}" >&2
      exit 1
    fi
    if [ "${destination_exists}" = true ] && find "${destination}" -type l -print -quit | grep -q .; then
      printf 'Docker: cannot resume legacy vault migration: destination contains symlinks: %s.\n' "${name}" >&2
      exit 1
    fi
    if [ "${source_exists}" = true ]; then
      mv "${source}" "${destination}"
    elif [ "${destination_exists}" != true ]; then
      printf 'Docker: cannot resume legacy vault migration: both source and destination are missing for %s.\n' "${name}" >&2
      exit 1
    fi
  done
  if [ -d "${legacy_vault}" ]; then
    rmdir "${legacy_vault}"
  fi

  git -C "${APP_VAULT_ROOT}" add -A
  head_tree=$(git -C "${APP_VAULT_ROOT}" rev-parse 'HEAD^{tree}')
  index_tree=$(git -C "${APP_VAULT_ROOT}" write-tree)
  if [ "${head_tree}" != "${index_tree}" ]; then
    git -C "${APP_VAULT_ROOT}" -c user.name="${APP_GIT_USER_NAME:-Docker}" \
      -c user.email="${APP_GIT_USER_EMAIL:-docker@app.local}" \
      commit -m "Migrate Docker vault root to notes"
  fi
  rm "${marker}"
}
establish_environment() {
  mkdir -p "${APP_VAULT_ROOT}" /state "${PRJ_CACHE}"
  migrate_legacy_vault_layout

  vault_is_empty=false
  if [ -d "${APP_VAULT_ROOT}" ]; then
    [ -n "$(ls -A "${APP_VAULT_ROOT}" 2>/dev/null || true)" ] || vault_is_empty=true
  else
    vault_is_empty=true
  fi

  git_initialized=false
  if [ -d "${APP_VAULT_ROOT}/.git" ] && git -C "${APP_VAULT_ROOT}" rev-parse --verify HEAD >/dev/null 2>&1; then
    git_initialized=true
  fi

  if [ "${vault_is_empty}" = true ] && [ "${git_initialized}" = false ]; then
    mkdir -p "${APP_VAULT_ROOT}"
    cp -a /seed/notes/. "${APP_VAULT_ROOT}/"
  fi

  if [ "${git_initialized}" = false ]; then
    git -C "${APP_VAULT_ROOT}" init
    git_user_name="${APP_GIT_USER_NAME:-Docker}"
    git_user_email="${APP_GIT_USER_EMAIL:-docker@app.local}"
    git -C "${APP_VAULT_ROOT}" config user.name "${git_user_name}"
    git -C "${APP_VAULT_ROOT}" config user.email "${git_user_email}"
  fi
  if [ -z "$(git -C "${APP_VAULT_ROOT}" rev-parse HEAD 2>/dev/null || true)" ]; then
    git -C "${APP_VAULT_ROOT}" add .
  fi
  if [ -z "$(git -C "${APP_VAULT_ROOT}" rev-parse HEAD 2>/dev/null || true)" ]; then
    git_user_name="${APP_GIT_USER_NAME:-Docker}"
    git_user_email="${APP_GIT_USER_EMAIL:-docker@app.local}"
    git -C "${APP_VAULT_ROOT}" -c user.name="${git_user_name}" -c user.email="${git_user_email}" \
      commit -m "Initialize Docker sample vault"
  fi

  venv_root=$(dirname "$(dirname "${NOTEDISCOVERY_PYTHON}")")
  NOTEDISCOVERY_SRC=""
  for site_packages in "${venv_root}"/lib/python*/site-packages; do
    if [ -d "${site_packages}/backend" ]; then
      NOTEDISCOVERY_SRC="${site_packages}"
      break
    fi
  done
  if [ -z "${NOTEDISCOVERY_SRC}" ]; then
    printf 'Docker: cannot locate the installed backend package under %s.\n' "${venv_root}" >&2
    exit 1
  fi
  export NOTEDISCOVERY_SRC NOTEDISCOVERY_PYTHON
  export APP_VAULT_ROOT APP_VAULT_STATE_DIR PRJ_CACHE
}

execute_process() {
  if [ -x /usr/bin/bwrap ]; then
    if bwrap --unshare-user --die-with-parent --ro-bind / / --proc /proc --dev /dev -- /usr/bin/true 2>/dev/null; then
      printf 'Docker: Bubblewrap user namespace isolation available.\n'
    else
      printf 'Docker: Bubblewrap user namespace isolation unavailable; Vault Search will fail.\n' >&2
    fi
  else
    printf 'Docker: Bubblewrap unavailable; Vault Search cannot prepare an isolated index.\n' >&2
  fi
  exec /usr/local/bin/app --open --headless
}

main "$@"
