#!/bin/sh
#DOC Print tracked project source files for inspection.
set -eu
: "${PRJ_ROOT:?PRJ_ROOT is not set; load the project environment first}"
cd "${PRJ_ROOT}"
git -c core.quotepath=false ls-files -- '*.rs' '*.sh' '*.nix' '*.toml' '*.css' '*.js' '*.html' '*.md' '*.json' '*.yaml' '*.yml' ':!:notes/**' |
  while IFS= read -r source_file; do
    [ -f "${source_file}" ] || continue
    printf '===== %s =====\n' "${source_file}"
    cat "${source_file}"
    printf '\n'
  done
