#!/bin/sh
set -eu
script_dir=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd -P)
python3 -B "${script_dir}/test_phase5_bundle_agent_trials.py"
