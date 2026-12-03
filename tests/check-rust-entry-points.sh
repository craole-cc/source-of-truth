#!/bin/sh
set -eu
script_dir=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd -P)
repo=$(CDPATH='' cd -- "${script_dir}/.." && pwd -P)
export PYTHONDONTWRITEBYTECODE=1

scratch=$(mktemp -d)
trap 'python3 -c "import shutil,sys; shutil.rmtree(sys.argv[1])" "${scratch}"' EXIT HUP INT TERM
mkdir -p "${scratch}/src/feature"
cat >"${scratch}/src/lib.rs" <<'EOF'
pub mod error;
pub mod feature;
EOF
cat >"${scratch}/src/error.rs" <<'EOF'
pub struct Error;
EOF
cat >"${scratch}/src/feature/mod.rs" <<'EOF'
pub mod leaf;
EOF
cat >"${scratch}/src/feature/leaf.rs" <<'EOF'
pub fn work() {}
EOF
rustdoc --edition 2024 --crate-name entry_fixture -Z unstable-options --output-format json \
  --document-private-items -o "${scratch}/doc" "${scratch}/src/lib.rs"
python3 "${repo}/build/check-rust-entry-points.py" "${scratch}/doc/entry_fixture.json"

# Actual rustdoc JSON must report implementation items in mod.rs even when
# they are private, nested, or accompanied by otherwise valid module wiring.
cat >"${scratch}/src/feature/mod.rs" <<'EOF'
pub mod leaf;
fn accidental_logic() {}
EOF
rustdoc --edition 2024 --crate-name entry_fixture -Z unstable-options --output-format json \
  --document-private-items -o "${scratch}/doc" "${scratch}/src/lib.rs"
if python3 "${repo}/build/check-rust-entry-points.py" "${scratch}/doc/entry_fixture.json" 2>"${scratch}/error"; then
  printf '%s\n' 'Expected implementation in mod.rs to be rejected' >&2
  exit 1
fi
rg -F 'accidental_logic' "${scratch}/error" >/dev/null

# An inline error module does not satisfy the required error.rs layout.
cat >"${scratch}/src/lib.rs" <<'EOF'
pub mod error { pub struct Error; }
pub mod feature;
EOF
rustdoc --edition 2024 --crate-name entry_fixture -Z unstable-options --output-format json \
  --document-private-items -o "${scratch}/doc" "${scratch}/src/lib.rs"
if python3 "${repo}/build/check-rust-entry-points.py" "${scratch}/doc/entry_fixture.json" 2>"${scratch}/error"; then
  printf '%s\n' 'Expected inline error module to be rejected' >&2
  exit 1
fi
rg -F 'implemented in error.rs' "${scratch}/error" >/dev/null

# Binary main is the single orchestration function allowed in main.rs.
mkdir -p "${scratch}/bin"
cat >"${scratch}/bin/main.rs" <<'EOF'
mod error;
mod app;
fn main() { app::run(); }
EOF
cat >"${scratch}/bin/error.rs" <<'EOF'
pub struct Error;
EOF
cat >"${scratch}/bin/app.rs" <<'EOF'
pub fn run() {}
EOF
rustdoc --edition 2024 --crate-name entry_binary -Z unstable-options --output-format json \
  --document-private-items -o "${scratch}/bin-doc" "${scratch}/bin/main.rs"
python3 "${repo}/build/check-rust-entry-points.py" "${scratch}/bin-doc/entry_binary.json"
