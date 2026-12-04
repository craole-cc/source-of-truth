#!/bin/sh
#DOC Run the experimental Markdown contract tests in the declared Nix environment.
set -eu
exec python3 "$(dirname "$0")/public-mirror-content-contract.py"
