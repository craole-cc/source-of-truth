#!/bin/sh
set -eu
script_dir=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd -P)
repo=$(CDPATH='' cd -- "${script_dir}/.." && pwd -P)
cargo test --quiet --manifest-path "${repo}/Cargo.toml" -p sot-xtask --bin check-error-exports --locked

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
cargo run --quiet --manifest-path "${repo}/Cargo.toml" -p sot-xtask --bin check-error-exports --locked -- "${scratch}/export_smoke.json"
# Public children of a private parent are not externally visible exports.
cat >"${scratch}/lib.rs" <<'EOF'
mod error;
EOF
cat >"${scratch}/error.rs" <<'EOF'
pub struct Error;
pub struct Report;
pub struct Result;
pub fn internal_helper() {}
EOF
rustdoc --edition 2024 --crate-name export_smoke -Z unstable-options --output-format json \
  --document-private-items -o "${scratch}" "${scratch}/lib.rs"
if cargo run --quiet --manifest-path "${repo}/Cargo.toml" -p sot-xtask --bin check-error-exports --locked -- "${scratch}/export_smoke.json" 2>"${scratch}/error"; then
  printf '%s\n' 'Expected the private error module to fail the public export check' >&2
  exit 1
fi
rg -F 'crate-root error module is not publicly visible' "${scratch}/error" >/dev/null
if rg -F 'internal_helper' "${scratch}/error" >/dev/null; then
  printf '%s\n' 'A public child of a private module was reported as an external export' >&2
  exit 1
fi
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
if cargo run --quiet --manifest-path "${repo}/Cargo.toml" -p sot-xtask --bin check-error-exports --locked -- "${scratch}/export_smoke.json" 2>"${scratch}/error"; then
  printf '%s\n' 'Expected a public error helper to be rejected' >&2
  exit 1
fi
rg -F 'prelude' "${scratch}/error" >/dev/null
