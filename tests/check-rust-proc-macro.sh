#!/bin/sh
set -eu
script_dir=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd -P)
repo=$(CDPATH='' cd -- "${script_dir}/.." && pwd -P)

scratch=$(mktemp -d)
trap 'rm -rf "${scratch}"' EXIT HUP INT TERM
mkdir -p "${scratch}/module"
cat >"${scratch}/lib.rs" <<'EOF'
mod error;
mod module;

mod __internal {
  extern crate proc_macro;

  pub mod prelude {
    pub use super::proc_macro::TokenStream;
  }
}

use __internal::prelude::*;

#[proc_macro]
pub fn sample(input: TokenStream) -> TokenStream {
  input
}
EOF
cat >"${scratch}/error.rs" <<'EOF'
use crate::__internal::prelude::*;

pub struct Error;
pub struct Report;
pub struct Result;
pub fn emit() {}
EOF
cat >"${scratch}/module.rs" <<'EOF'
pub mod __internal {
  pub mod prelude {}
}

pub mod prelude {
  use super::__internal::prelude::*;

  pub fn operation() {}
}
EOF
rustdoc --edition 2024 --crate-type proc-macro --crate-name proc_macro_fixture \
  -Z unstable-options --output-format json --document-private-items \
  -o "${scratch}/doc" "${scratch}/lib.rs"
cargo run --quiet --manifest-path "${repo}/Cargo.toml" -p sot-xtask --bin check-rust-entry-points --locked -- "${scratch}/doc/proc_macro_fixture.json"
cargo run --quiet --manifest-path "${repo}/Cargo.toml" -p sot-xtask --bin check-error-exports --locked -- "${scratch}/doc/proc_macro_fixture.json"
cargo run --quiet --manifest-path "${repo}/Cargo.toml" -p sot-xtask --bin check-rust-public-prelude --locked -- "${scratch}/doc/proc_macro_fixture.json"

# The required root macro is allowed, while unrelated root implementation remains rejected.
cat >>"${scratch}/lib.rs" <<'EOF'

fn accidental_root_logic() {}
EOF
rustdoc --edition 2024 --crate-type proc-macro --crate-name proc_macro_fixture \
  -Z unstable-options --output-format json --document-private-items \
  -o "${scratch}/doc" "${scratch}/lib.rs"
if cargo run --quiet --manifest-path "${repo}/Cargo.toml" -p sot-xtask --bin check-rust-entry-points --locked -- "${scratch}/doc/proc_macro_fixture.json" 2>"${scratch}/error"; then
  printf '%s\n' 'Expected unrelated root logic in a proc-macro crate to be rejected' >&2
  exit 1
fi
rg -F 'accidental_root_logic' "${scratch}/error" >/dev/null

# A direct dependency import in lib.rs is not excused as entry-point wiring.
cat >>"${scratch}/lib.rs" <<'EOF'

use std::fmt::Debug;
EOF
rustdoc --edition 2024 --crate-type proc-macro --crate-name proc_macro_fixture \
  -Z unstable-options --output-format json --document-private-items \
  -o "${scratch}/doc" "${scratch}/lib.rs"
if cargo run --quiet --manifest-path "${repo}/Cargo.toml" -p sot-xtask --bin check-rust-public-prelude --locked -- "${scratch}/doc/proc_macro_fixture.json" 2>"${scratch}/error"; then
  printf '%s\n' 'Expected a direct dependency import in lib.rs to be rejected' >&2
  exit 1
fi
rg -F 'imports std::fmt::Debug directly' "${scratch}/error" >/dev/null
