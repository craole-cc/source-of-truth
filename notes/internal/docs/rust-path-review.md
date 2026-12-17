---
id: fact-rust-path-review
type: fact
title: Rust Path Review
created: 2026-12-15
modified: 2026-12-15
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [documentation]
---

# Rust Path Review

For a new Rust library, Clippy's `absolute_paths` lint can help find qualified implementation paths that bypass the
crate prelude. Run it from the crate directory in the declared Nix environment:

```sh
cargo clippy --lib -- -W clippy::absolute_paths
```

Review each warning against the published imports rule. In particular, Clippy can warn on the required
`crate::__internal::prelude` wiring itself. If the crate has no existing Clippy configuration, a temporary
`clippy.toml` containing the following setting can reduce that noise:

```toml
absolute-paths-allowed-crates = ["crate"]
```

Set `CLIPPY_CONF_DIR` to the temporary file's directory when running the command. Do not silently override an existing
Clippy configuration: `CLIPPY_CONF_DIR` changes the configuration Clippy reads. Preserve or deliberately merge the
crate's configuration when using this option.

Allowing `crate` also hides other qualified crate paths, including paths that may bypass the prelude. The lint also
misses some short paths, macro expansions, and import forms. It is a review aid, not proof of full compliance; review
the source and document justified visibility or dependency-cycle exceptions. The `tests/check-rust-path-review.sh`
fixture exercises the pinned lint against a direct `std::fmt::Error` and ordinary crate-prelude wiring.
