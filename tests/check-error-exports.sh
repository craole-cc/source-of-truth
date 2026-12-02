#!/bin/sh
set -eu
script_dir=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd -P)
repo=$(CDPATH='' cd -- "${script_dir}/.." && pwd -P)
export PYTHONDONTWRITEBYTECODE=1
python3 "${script_dir}/check-error-exports.py"

# Exercise the parser against actual output from the selected rustdoc toolchain.
scratch=$(mktemp -d)
trap 'rm -rf "${scratch}"' EXIT HUP INT TERM
cat >"${scratch}/lib.rs" <<'EOF'
pub mod error {
    pub struct Error;
    pub struct Report;
    pub struct Result;
}
EOF
rustdoc --edition 2024 --crate-name export_smoke -Z unstable-options --output-format json \
  --document-private-items -o "${scratch}" "${scratch}/lib.rs"
python3 "${repo}/build/check-error-exports.py" "${scratch}/export_smoke.json"
# A second public item in the error module is rejected by the same real output format.
cat >"${scratch}/lib.rs" <<'EOF'
pub mod error {
    pub struct Error;
    pub struct Report;
    pub struct Result;
    pub mod prelude {}
}
EOF
rustdoc --edition 2024 --crate-name export_smoke -Z unstable-options --output-format json \
  --document-private-items -o "${scratch}" "${scratch}/lib.rs"
if python3 "${repo}/build/check-error-exports.py" "${scratch}/export_smoke.json" 2>"${scratch}/error"; then
  printf '%s\n' 'Expected a public error helper to be rejected' >&2
  exit 1
fi
rg -F 'prelude' "${scratch}/error" >/dev/null
