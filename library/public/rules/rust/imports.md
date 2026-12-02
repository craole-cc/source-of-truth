---
id: rule-rust-imports
type: rule
title: Rust imports
created: 2026-12-01
modified: 2026-12-01
author: manual
source_tool: codex
visibility: public
lifecycle: active
tags: [rust, rules]
scope: {languages: [rust]}
summary: Route implementation imports through the crate prelude.
always: false
version: 1
---

Put implementation imports in `crate::__internal::prelude`, including names used by only one implementation module.
This applies to crate modules, workspace crates, dependencies, and `std`, including functions, types, traits, macros,
and aliases. When you edit a leaf module, move its implementation imports into the crate-root prelude and start the
file with this import.

```rust
use crate::__internal::prelude::*;
```

Use descriptive aliases at that central import site to resolve clashes or give a name its intended context. For
example, define `std::io::Error as IOError`, `std::result::Result as StdResult`, and dependency error aliases in the
crate-root prelude, then use those names directly in implementation files. Import functions such as `create_dir_all`
and types such as `PathBuf` there too, instead of repeatedly qualifying them as `std::fs::create_dir_all` or
`std::path::PathBuf` in implementation bodies.

```rust
// lib.rs
pub mod __internal {
  pub mod prelude {
    pub use {
      crate::error::{Error, Result},
      std::{
        fs::{create_dir_all, OpenOptions},
        io::{Error as IOError, Write},
        path::PathBuf,
        result::Result as StdResult,
      },
    };
  }
}
```

Group imports and re-exports in `use { ... };` or `pub use { ... };` blocks. Put platform- or feature-gated imports in
separate statements carrying the matching `#[cfg(...)]`; do not put those attributes inside a grouped import tree.
Keep imports local when moving them to the crate root would require widening private visibility or would create a
dependency cycle. Module declarations, public re-exports, and macro installation belong in the modules they wire.
Imports used only in tests and platform-specific imports belong behind the matching `cfg`. During review, check edited
leaf modules for direct dependency imports, function-local imports, and qualified paths that bypass the prelude.

Define consumer-facing aliases in the relevant public prelude, with the module and crate context described above.
Re-export the underlying type rather than introducing a wrapper just to rename it. Refer to a module named `core` as
`self::core` in `pub use` to distinguish it from Rust's built-in `core` crate.
