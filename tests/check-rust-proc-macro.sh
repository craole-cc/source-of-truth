#!/bin/sh
set -eu
script_dir=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd -P)
repo=$(CDPATH='' cd -- "${script_dir}/.." && pwd -P)
export PYTHONDONTWRITEBYTECODE=1

scratch=$(mktemp -d)
trap 'python3 -c "import shutil,sys; shutil.rmtree(sys.argv[1])" "${scratch}"' EXIT HUP INT TERM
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
python3 "${repo}/build/check-rust-entry-points.py" "${scratch}/doc/proc_macro_fixture.json"
python3 "${repo}/build/check-error-exports.py" "${scratch}/doc/proc_macro_fixture.json"
python3 "${repo}/build/check-rust-public-prelude.py" "${scratch}/doc/proc_macro_fixture.json"

# The required root macro is allowed, while unrelated root implementation remains rejected.
cat >>"${scratch}/lib.rs" <<'EOF'

fn accidental_root_logic() {}
EOF
rustdoc --edition 2024 --crate-type proc-macro --crate-name proc_macro_fixture \
  -Z unstable-options --output-format json --document-private-items \
  -o "${scratch}/doc" "${scratch}/lib.rs"
if python3 "${repo}/build/check-rust-entry-points.py" "${scratch}/doc/proc_macro_fixture.json" 2>"${scratch}/error"; then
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
if python3 "${repo}/build/check-rust-public-prelude.py" "${scratch}/doc/proc_macro_fixture.json" 2>"${scratch}/error"; then
  printf '%s\n' 'Expected a direct dependency import in lib.rs to be rejected' >&2
  exit 1
fi
rg -F 'imports std::fmt::Debug directly' "${scratch}/error" >/dev/null
