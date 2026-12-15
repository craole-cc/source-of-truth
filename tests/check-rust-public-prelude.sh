#!/bin/sh
set -eu
script_dir=$(CDPATH='' cd -- "$(dirname -- "$0")" && pwd -P)
repo=$(CDPATH='' cd -- "${script_dir}/.." && pwd -P)
cargo test --quiet --manifest-path "${repo}/Cargo.toml" -p sot-xtask --bin check-rust-public-prelude --locked

scratch=$(mktemp -d)
trap 'rm -rf "${scratch}"' EXIT HUP INT TERM
mkdir -p "${scratch}/src"
cat >"${scratch}/src/lib.rs" <<'EOF'
pub mod error {
    pub struct Error;
    pub struct Report;
    pub type Result<T> = std::result::Result<T, Error>;
}
pub mod __internal {
    pub mod prelude {
        pub use std::string::String;
    }
}
pub mod ports;
pub mod prelude {
    pub use crate::ports::prelude::*;
}
pub use error::{Error, Report, Result};
pub use ports::parse_port;
pub use prelude::*;
EOF
cat >"${scratch}/src/ports.rs" <<'EOF'
use {
    std::fmt::Debug,
    crate::__internal::prelude::*,
};

pub fn parse_port(input: String) -> String {
    input
}

pub mod prelude {
    pub use super::parse_port as ports_parse_port;
}
EOF
rustdoc --edition 2024 --crate-name prelude_smoke -Z unstable-options --output-format json \
  --document-private-items -o "${scratch}" "${scratch}/src/lib.rs"
cargo run --quiet --manifest-path "${repo}/Cargo.toml" -p sot-xtask --bin check-rust-public-prelude --locked -- "${scratch}/prelude_smoke.json"
