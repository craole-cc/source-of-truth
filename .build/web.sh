#!/bin/sh
#DOC Run the landing page
set -eu
: "${PRJ_ROOT:?PRJ_ROOT is not set; source .build/env.sh first}"
cd "${PRJ_ROOT}"
exec cargo run -p sot-web-topcoat -- "$@"
