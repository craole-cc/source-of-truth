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
  : "${SOT_VAULT_ROOT:=/vault/library}"
  : "${SOT_VAULT_STATE_DIR:=/state/vault-index}"
  : "${PRJ_CACHE:=/state/cache}"
  : "${NOTEDISCOVERY_PYTHON:=/opt/sot/venv/bin/python}"
  vault_is_empty=false
}

establish_environment() {
  mkdir -p /vault /state "${PRJ_CACHE}"

  vault_is_empty=false
  if [ -d "${SOT_VAULT_ROOT}" ]; then
    [ -n "$(ls -A "${SOT_VAULT_ROOT}" 2>/dev/null || true)" ] || vault_is_empty=true
  else
    vault_is_empty=true
  fi

  git_initialized=false
  if [ -d /vault/.git ] && git -C /vault rev-parse --verify HEAD >/dev/null 2>&1; then
    git_initialized=true
  fi

  if [ "${vault_is_empty}" = true ] && [ "${git_initialized}" = false ]; then
    mkdir -p "${SOT_VAULT_ROOT}"
    cp -a /seed/library/. "${SOT_VAULT_ROOT}/"
  fi

  if [ "${git_initialized}" = false ]; then
    git -C /vault init
    git_user_name="${SOT_GIT_USER_NAME:-Docker Source of Truth}"
    git_user_email="${SOT_GIT_USER_EMAIL:-docker@source-of-truth.local}"
    git -C /vault config user.name "${git_user_name}"
    git -C /vault config user.email "${git_user_email}"
  fi
  if [ -z "$(git -C /vault rev-parse HEAD 2>/dev/null || true)" ]; then
    git -C /vault add library
  fi
  if [ -z "$(git -C /vault rev-parse HEAD 2>/dev/null || true)" ]; then
    git_user_name="${SOT_GIT_USER_NAME:-Docker Source of Truth}"
    git_user_email="${SOT_GIT_USER_EMAIL:-docker@source-of-truth.local}"
    git -C /vault -c user.name="${git_user_name}" -c user.email="${git_user_email}" \
      commit -m "Initialize Docker sample vault"
  fi

  NOTEDISCOVERY_SRC=$(
    "${NOTEDISCOVERY_PYTHON}" - <<'PY'
import backend
from pathlib import Path
print(Path(backend.__file__).resolve().parent.parent)
PY
  )
  export NOTEDISCOVERY_SRC NOTEDISCOVERY_PYTHON
  export SOT_VAULT_ROOT SOT_VAULT_STATE_DIR PRJ_CACHE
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
  exec /usr/local/bin/source-of-truth --open --headless
}

main "$@"
