#!/bin/sh
#DOC Verify rule selection requires explicit identity for project-specific scopes.
set -eu

root=$(CDPATH='' cd "$(dirname "$0")/.." && pwd -P)
PYTHONDONTWRITEBYTECODE=1 python3 "${root}/tests/select_rules.py"
