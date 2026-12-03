#!/bin/sh
#DOC Verify public skill selection is bounded and excludes private visibility.
set -eu

root=$(CDPATH='' cd "$(dirname "$0")/.." && pwd -P)
PYTHONDONTWRITEBYTECODE=1 python3 "${root}/tests/select_skills.py"
