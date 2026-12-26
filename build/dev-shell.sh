#!/bin/sh
# shellcheck enable=all
# shellcheck disable=SC1107,SC1091,SC2154
# Sourced by the Nix shell hook; keep exports in the caller's shell.
: "${prj_dev_model_cache:?}" "${prj_dev_model_seed:?}" "${prj_dev_bwrap?}" "${prj_dev_true:?}"
case ${PRJ_MODEL_CACHE_SEED:-} in
"" | "${prj_dev_model_cache}") export PRJ_MODEL_CACHE_SEED="${prj_dev_model_seed}" ;;
*) ;;
esac
if [ -n "${prj_dev_bwrap}" ] &&
  [ -z "${PRJ_BWRAP:-}" ] &&
  [ -x /usr/bin/bwrap ] &&
  ! "${prj_dev_bwrap}" --ro-bind / / "${prj_dev_true}" >/dev/null 2>&1 &&
  /usr/bin/bwrap --ro-bind / / "${prj_dev_true}" >/dev/null 2>&1; then
  export PRJ_BWRAP=/usr/bin/bwrap
fi
if [ -f "${PWD}/Cargo.toml" ]; then
  eval "$(cargo run -q --locked --manifest-path "${PWD}/Cargo.toml" -p xtask --bin dev-env)"
  case ${PRJ_DEV_INITIALIZED:-} in
  "${PWD}") ;;
  *)
    export PRJ_DEV_INITIALIZED="${PWD}"
    case ${PRJ_DEV_SERVE:-1} in
    1)
      prj_lock="${PRJ_CACHE:-${PWD}/.cache}/run/app.lock"
      prj_running=0
      if [ -f "${prj_lock}" ] && [ ! -L "${prj_lock}" ]; then
        flock -n -E 42 "${prj_lock}" true || {
          [ "$?" -ne 42 ] || prj_running=1
        }
      fi
      case ${prj_running} in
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
      unset prj_lock prj_running
      ;;
    *) ;;
    esac
    ;;
  esac
else
  printf '%s\n' 'Source of Truth startup skipped: enter nix develop from the checkout root.' >&2
fi
