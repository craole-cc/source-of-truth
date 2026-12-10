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
  first_vault_entry=
}

establish_environment() {
  mkdir -p /vault /state "${PRJ_CACHE}"

  vault_is_empty=false
  if [ -d "${SOT_VAULT_ROOT}" ]; then
    first_vault_entry=$(find "${SOT_VAULT_ROOT}" -mindepth 1 -print -quit 2>/dev/null || true)
    [ -n "${first_vault_entry}" ] || vault_is_empty=true
  else
    vault_is_empty=true
  fi
  if [ "${vault_is_empty}" = true ]; then
    mkdir -p "${SOT_VAULT_ROOT}"
    cp -a /seed/library/. "${SOT_VAULT_ROOT}/"
  fi

  if [ ! -d /vault/.git ]; then
    git -C /vault init
    git -C /vault config user.name "Docker Source of Truth"
    git -C /vault config user.email "docker@source-of-truth.local"
  fi
  if [ -z "$(git -C /vault rev-parse HEAD 2>/dev/null || true)" ]; then
    git -C /vault add library
  fi
  if [ -z "$(git -C /vault rev-parse HEAD 2>/dev/null || true)" ]; then
    git -C /vault -c user.name="Docker Source of Truth" -c user.email="docker@source-of-truth.local" \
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
    printf 'Docker: Bubblewrap available; Vault Search isolation depends on container runtime settings.\n'
  else
    printf 'Docker: Bubblewrap unavailable; Vault Search cannot prepare an isolated index.\n' >&2
  fi
  exec /usr/local/bin/source-of-truth --open --headless
}

main "$@"
