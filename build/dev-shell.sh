#!/bin/sh
# shellcheck enable=all
# shellcheck disable=SC1107,SC1091,SC2154
# Sourced by the Nix shell hook; keep exports in the caller's shell.
: "${sot_dev_model_cache:?}" "${sot_dev_model_seed:?}" "${sot_dev_bwrap?}" "${sot_dev_true:?}"
case ${SOT_MODEL_CACHE_SEED:-} in
"" | "${sot_dev_model_cache}") export SOT_MODEL_CACHE_SEED="${sot_dev_model_seed}" ;;
*) ;;
esac
if [ -n "${sot_dev_bwrap}" ] &&
  [ -z "${SOT_BWRAP:-}" ] &&
  [ -x /usr/bin/bwrap ] &&
  ! "${sot_dev_bwrap}" --ro-bind / / "${sot_dev_true}" >/dev/null 2>&1 &&
  /usr/bin/bwrap --ro-bind / / "${sot_dev_true}" >/dev/null 2>&1; then
  export SOT_BWRAP=/usr/bin/bwrap
fi
if [ -f "${PWD}/build/env.sh" ]; then
  . "${PWD}/build/env.sh"
  case ${SOT_DEV_INITIALIZED:-} in
  "${PWD}") ;;
  *)
    export SOT_DEV_INITIALIZED="${PWD}"
    case ${SOT_DEV_SERVE:-1} in
    1)
      sot_lock="${PRJ_CACHE:-${PWD}/.cache}/run/app.lock"
      sot_running=0
      if [ -f "${sot_lock}" ] && [ ! -L "${sot_lock}" ]; then
        flock -n -E 42 "${sot_lock}" true || {
          [ "$?" -ne 42 ] || sot_running=1
        }
      fi
      case ${sot_running} in
      1)
        gum style 'Source of Truth is already running for this checkout.'
        ;;
      *)
        if [ ! -t 0 ] || gum confirm 'Start Source of Truth and prepare the selected vault?'; then
          gum style --bold 'Starting Source of Truth'
          if ! "${PRJ_SCRIPTS}/web.sh" --headless --detach; then
            gum style --foreground 1 'Startup failed. Run .serve to inspect the error or complete vault setup.' >&2
          fi
        else
          gum style 'Startup skipped. Run .serve when you are ready.'
        fi
        ;;
      esac
      unset sot_lock sot_running
      ;;
    *) ;;
    esac
    ;;
  esac
else
  printf '%s\n' 'Source of Truth startup skipped: enter nix develop from the checkout root.' >&2
fi
