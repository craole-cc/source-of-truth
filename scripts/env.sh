#!/bin/sh
# Source this file to add project scripts and initialize vault defaults.
PRJ_ROOT=${PRJ_ROOT:-$(git rev-parse --show-toplevel)}
PRJ_SCRIPTS=${PRJ_SCRIPTS:-"${PRJ_ROOT}/scripts"}
export PRJ_ROOT PRJ_SCRIPTS
PATH="${PRJ_SCRIPTS}:${PATH}"
export PATH
if defaults=$(sh "${PRJ_SCRIPTS}/toolchain.sh" env); then
  eval "${defaults}"
  unset defaults
else
  return 1
fi
