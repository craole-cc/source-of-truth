#!/bin/sh
set -eu
script_dir=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd -P)
repo=$(CDPATH='' cd -- "${script_dir}/.." && pwd -P)

cargo test --quiet --manifest-path "${repo}/Cargo.toml" -p sot-xtask --bin check-rust-entry-points --locked

scratch=$(mktemp -d)
trap 'rm -rf "${scratch}"' EXIT HUP INT TERM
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
cargo run --quiet --manifest-path "${repo}/Cargo.toml" -p sot-xtask --bin check-rust-entry-points --locked -- "${scratch}/doc/entry_fixture.json"

# Implementation in the crate root must fail even if it is private.
cat >"${scratch}/src/lib.rs" <<'EOF'
pub mod error;
pub mod feature;
fn accidental_root_logic() {}
EOF
rustdoc --edition 2024 --crate-name entry_fixture -Z unstable-options --output-format json \
  --document-private-items -o "${scratch}/doc" "${scratch}/src/lib.rs"
if cargo run --quiet --manifest-path "${repo}/Cargo.toml" -p sot-xtask --bin check-rust-entry-points --locked -- "${scratch}/doc/entry_fixture.json" 2>"${scratch}/error"; then
  printf '%s\n' 'Expected implementation in lib.rs to be rejected' >&2
  exit 1
fi
rg -F 'accidental_root_logic' "${scratch}/error" >/dev/null

# A crate with no error module must fail, even when its entry point has no logic.
printf '%s\n' 'pub mod feature;' >"${scratch}/src/lib.rs"
rustdoc --edition 2024 --crate-name entry_fixture -Z unstable-options --output-format json \
  --document-private-items -o "${scratch}/doc" "${scratch}/src/lib.rs"
if cargo run --quiet --manifest-path "${repo}/Cargo.toml" -p sot-xtask --bin check-rust-entry-points --locked -- "${scratch}/doc/entry_fixture.json" 2>"${scratch}/error"; then
  printf '%s\n' 'Expected a missing crate-root error module to be rejected' >&2
  exit 1
fi
rg -F 'expected exactly one crate-root error module' "${scratch}/error" >/dev/null
cat >"${scratch}/src/lib.rs" <<'EOF'
pub mod error;
pub mod feature;
EOF

# Actual rustdoc JSON must report implementation items in mod.rs even when
# they are private, nested, or accompanied by otherwise valid module wiring.
cat >"${scratch}/src/feature/mod.rs" <<'EOF'
pub mod leaf;
fn accidental_logic() {}
EOF
rustdoc --edition 2024 --crate-name entry_fixture -Z unstable-options --output-format json \
  --document-private-items -o "${scratch}/doc" "${scratch}/src/lib.rs"
if cargo run --quiet --manifest-path "${repo}/Cargo.toml" -p sot-xtask --bin check-rust-entry-points --locked -- "${scratch}/doc/entry_fixture.json" 2>"${scratch}/error"; then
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
if cargo run --quiet --manifest-path "${repo}/Cargo.toml" -p sot-xtask --bin check-rust-entry-points --locked -- "${scratch}/doc/entry_fixture.json" 2>"${scratch}/error"; then
  printf '%s\n' 'Expected inline error module to be rejected' >&2
  exit 1
fi
rg -F 'implemented in error.rs' "${scratch}/error" >/dev/null

# Binary main is the single orchestration function allowed in main.rs.
mkdir -p "${scratch}/bin"
cat >"${scratch}/bin/main.rs" <<'EOF'
mod error;
mod app;
fn main() {
  app::prepare();
  if app::should_start() {
    app::run();
  }
}
EOF
cat >"${scratch}/bin/error.rs" <<'EOF'
pub struct Error;
EOF
cat >"${scratch}/bin/app.rs" <<'EOF'
pub fn prepare() {}
pub fn should_start() -> bool { true }
pub fn run() {}
EOF
rustdoc --edition 2024 --crate-name entry_binary -Z unstable-options --output-format json \
  --document-private-items -o "${scratch}/bin-doc" "${scratch}/bin/main.rs"
cargo run --quiet --manifest-path "${repo}/Cargo.toml" -p sot-xtask --bin check-rust-entry-points --locked -- "${scratch}/bin-doc/entry_binary.json"

# Only the binary crate's direct main definition is exempt from the wiring
# restriction; orchestration in its body remains valid.
cat >"${scratch}/bin/main.rs" <<'EOF'
mod error;
mod app;
fn main() { app::run(); }
fn local_helper() { app::prepare(); }
EOF
rustdoc --edition 2024 --crate-name entry_binary -Z unstable-options --output-format json \
  --document-private-items -o "${scratch}/bin-doc" "${scratch}/bin/main.rs"
if cargo run --quiet --manifest-path "${repo}/Cargo.toml" -p sot-xtask --bin check-rust-entry-points --locked -- "${scratch}/bin-doc/entry_binary.json" 2>"${scratch}/error"; then
  printf '%s\n' 'Expected a helper function in binary main.rs to be rejected' >&2
  exit 1
fi
rg -F 'local_helper' "${scratch}/error" >/dev/null

# A nested main.rs function named main is not the binary crate entry point.
mkdir -p "${scratch}/bin/nested"
cat >"${scratch}/bin/main.rs" <<'EOF'
mod error;
mod app;
#[path = "nested/main.rs"] mod nested;
fn main() { if app::should_start() { nested::main(); } }
EOF
cat >"${scratch}/bin/nested/main.rs" <<'EOF'
pub fn main() {}
EOF
rustdoc --edition 2024 --crate-name entry_binary -Z unstable-options --output-format json \
  --document-private-items -o "${scratch}/bin-doc" "${scratch}/bin/main.rs"
if cargo run --quiet --manifest-path "${repo}/Cargo.toml" -p sot-xtask --bin check-rust-entry-points --locked -- "${scratch}/bin-doc/entry_binary.json" 2>"${scratch}/error"; then
  printf '%s\n' 'Expected nested main.rs function to be rejected' >&2
  exit 1
fi
rg -F 'nested/main.rs' "${scratch}/error" >/dev/null
rg -F 'defines function main' "${scratch}/error" >/dev/null

# A binary may re-export its main orchestration from an implementation module.
cat >"${scratch}/bin/main.rs" <<'EOF'
mod error;
mod app;
pub use app::main;
EOF
cat >"${scratch}/bin/app.rs" <<'EOF'
pub fn main() {
  prepare();
  if should_start() { run(); }
}
fn prepare() {}
fn should_start() -> bool { true }
fn run() {}
EOF
rustdoc --edition 2024 --crate-name entry_binary -Z unstable-options --output-format json \
  --document-private-items -o "${scratch}/bin-doc" "${scratch}/bin/main.rs"
cargo run --quiet --manifest-path "${repo}/Cargo.toml" -p sot-xtask --bin check-rust-entry-points --locked -- "${scratch}/bin-doc/entry_binary.json"
