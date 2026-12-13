#!/bin/sh
#DOC Check Clippy path diagnostics against implementation and prelude wiring.
set -eu

scratch=$(mktemp -d)
trap 'python3 -c "import shutil,sys; shutil.rmtree(sys.argv[1])" "${scratch}"' EXIT HUP INT TERM
mkdir -p "${scratch}/src" "${scratch}/config"
cat >"${scratch}/Cargo.toml" <<'EOF'
[package]
name = "path-review-fixture"
version = "0.1.0"
edition = "2024"
EOF
printf '%s\n' 'absolute-paths-allowed-crates = ["crate"]' >"${scratch}/config/clippy.toml"
cat >"${scratch}/src/lib.rs" <<'EOF'
pub mod __internal {
    pub mod prelude {
        pub use std::fmt::{Display, Formatter, Result as FmtResult};
    }
}
pub mod subject;
EOF
cat >"${scratch}/src/subject.rs" <<'EOF'
pub mod prelude {
    pub use crate::__internal::prelude::*;
}
use crate::__internal::prelude::*;
pub struct Value;
impl Display for Value {
    fn fmt(&self, f: &mut Formatter<'_>) -> FmtResult { write!(f, "value") }
}
EOF
CLIPPY_CONF_DIR="${scratch}/config" cargo clippy --manifest-path "${scratch}/Cargo.toml" \
  --offline --lib -- -D clippy::absolute_paths >"${scratch}/output" 2>&1 || {
    cat "${scratch}/output" >&2
    exit 1
  }
python3 - "${scratch}/src/subject.rs" <<'PY'
from pathlib import Path
import sys

path = Path(sys.argv[1])
path.write_text(path.read_text().replace("-> FmtResult", "-> Result<(), std::fmt::Error>"))
PY
if CLIPPY_CONF_DIR="${scratch}/config" cargo clippy --manifest-path "${scratch}/Cargo.toml" \
  --offline --lib -- -D clippy::absolute_paths >"${scratch}/output" 2>&1; then
  printf '%s\n' 'Expected a qualified implementation type to be reported' >&2
  exit 1
fi
rg -F 'std::fmt::Error' "${scratch}/output" >/dev/null
