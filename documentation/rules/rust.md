# Rust Style

Keep crate roots small. `lib.rs` and `main.rs` declare modules, arrange imports and re-exports, and define preludes. Put
implementation and tests in focused modules. A binary can import its `main` function from its implementation module.

## Errors

Give each crate its own `Error` and `Result` types in `error.rs`. Use `thiserror` for error definitions and `miette` for
diagnostics. Include useful context in error variants and preserve the underlying source when available. Library crates
re-export their `Error` and `Result` at the crate root.

## Preludes and Exports

Keep implementations in separate, focused files. Each module defines an `__internal::prelude` for the names used
within its scope and a `prelude` for descriptive exports consumed by its parent. Re-export the internal prelude at the
module root; at the crate root, also re-export the public prelude. Keep the original item available through its owning
module.

As an item moves outward, add the owning module's name and any configured prefix or suffix. Constants use
`SCREAMING_SNAKE_CASE`, types use `PascalCase`, and functions use `snake_case`. For example, with crate prefix `web` and
an `app` suffix `copy`, a constant defined in `content/app.rs` is available at:

```text
content::app::TITLE
content::app::__internal::prelude::TITLE
content::app::prelude::APP_TITLE_COPY
content::__internal::prelude::APP_TITLE_COPY
content::APP_TITLE_COPY
content::prelude::CONTENT_APP_TITLE_COPY
__internal::prelude::CONTENT_APP_TITLE_COPY
prelude::WEB_CONTENT_APP_TITLE_COPY
WEB_CONTENT_APP_TITLE_COPY
```

Apply custom affixes at the configured level; retain the contextual original name at its definition. Avoid alias
collisions, and use conditional exports that match the items they refer to. Keep shared implementation imports in the
crate root's `__internal::prelude`, as described below. Preserve restricted visibility for implementation details.

### Macro Support

Use the public `sot-macros` entry point for procedural attributes. `#[sot_macros::prelude(...)]` currently handles an
inline module, and `#[sot_macros::exports(...)]` handles an inline module tree. The latter accepts a root prefix and
nested prefix or suffix options. Both allow rustfmt to format the Rust items in their annotated modules.

Import `use sot_macros::prelude::*;` to bring `export_tree!` and `export_module!` into scope. `export_tree!` provides
one crate-root configuration for separate native modules. Each participating source file calls `export_module!`
with its path in the tree, such as
`export_module!(content::app)`. The crate-root internal prelude calls `export_module!(crate, internal)`.
Rust loads the modules through ordinary `mod` declarations. The generator uses the pinned nightly toolchain to track
the source files and directories it inspects.

The procedural macro crate keeps its error types and shared diagnostic handling in `error.rs`.
Its `thiserror` enum wraps `syn::Error` in `Error::Macro` so compiler diagnostics retain the original source spans.

With `overrides { ... }`, native `pub mod` declarations supply the hierarchy. A module joins the export tree
through one unconditional, top-level `export_module!(module_path)` hook. Discovery follows participating parents
and skips modules without a hook. List only changes to the defaults in `overrides`, or use `overrides {}` when
there are none. The earlier `modules { ... }` form still selects a tree explicitly.

Set `root` to the invoking crate-root file relative to the package manifest, such as `src/lib.rs`, so editors can
expand the macro without relying on the invocation span. The scanner collects public constants, structs, enums,
functions, and type aliases. It supports ordinary item-level `cfg`. Conditional module declarations, `#[path]`,
unmarked public imports, other item macros, and attributes that can transform scanned items are unsupported.

For an existing crate with handwritten preludes, set `merge = true` in the configuration and call
`export_module!(crate, internal)` and `export_module!(crate, public)` inside the corresponding root preludes.
The caller owns the root re-exports in this mode. Topcoat uses it for its `pages` tree and `server` module.
At the crate root, `module_aliases = true` applies the crate prefix to module aliases as well as item aliases.
Set `module_prefix = "web_topcoat"` on a parent to give each configured child module an alias such as
`web_topcoat_shared`. This setting leaves the aliases for individual items unchanged. An explicit
`child as alias` overrides a generated module alias. The parent exposes the alias in both preludes and
keeps the original child name in its internal prelude. A hook such as
`export_module!(views, prelude as _prelude)` also preserves an older name for the internal prelude.
Use `export_module!(manual => pub use path::*;)` to keep an existing public re-export at its original path
without adding it to the generated hierarchy. A module that owns its preludes can insert generated entries with
`export_module!(module_path, internal)` and `export_module!(module_path, public)`.
If a module wraps shared content with its own preludes, set `inherit = crate::path::to::content` in the tree
and use the ordinary `export_module!(module_path)` hook. The hook keeps the inherited exports at the module
and prelude paths without generating new names for them in the parent.
Use `export_module!(module_path, compat)` when migrating an older prelude that exposed both original
and descriptive aliases internally.

Keep the crate root's public re-exports available when moving implementation into modules. Follow the workspace's
`.rustfmt.toml` for formatting.

## Code Styleguide

The `tasks/` crate is the owner's reference implementation for how M2M code
should be organized and written. Follow these conventions in new work.
Adapt existing code when working in that area; do not reformat or restructure
unrelated features merely to make them match.

### Organize by Responsibility

Use feature folders and small files with concrete responsibilities.
The task crate separates `model/`, `error/`, and `store/`; its store separates
operation sequencing (`core.rs`), encoding and validation (`record.rs`), and
filesystem mechanics (`files.rs`). Keep `lib.rs` and module entry points
focused on wiring. Split a file when it contains distinct responsibilities,
rather than at an arbitrary line count. Name files for what they own.
Keep functions that implement one operation together, and avoid speculative
abstractions.

Put workspace defaults, shared environment overrides, and shared path resolution in `configuration`. Keep the operations
that use those values in their owning crate. For example, `configuration` resolves the runtime directory and defines
registry filenames. `controller` opens the lock, reads and writes the registries, and manages child processes.

### Make Imports and Exports Deliberate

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

### Keep Models, Requests, and Operations Separate

Use a request type for caller-entered data. The store assigns system-owned
fields such as schema version, initial state, and creation time. Put field
validation with the model and apply it to both new and decoded records.

Store methods sequence the operation. File helpers own filesystem mechanics;
record helpers own serialization and decoding. Framework adapters translate
arguments or forms into requests and call the same crate operations.

Keep reusable crates independent of CLI, web, model providers, and agent
runtimes. Declare versions in workspace dependencies and inherit them in members.

`tools/` (`tools`) provides reusable research operations. Its optional
`runtime` feature enables the shared AI harness and its Rig dependencies.

### Write Explicit, Readable Rust

Use descriptive snake_case functions and fields, PascalCase types, and
SCREAMING_SNAKE_CASE constants. Prefer guard clauses and early returns for
invalid input. Separate logical steps with blank lines. Use `?` for propagation
and small named helpers for repeated mechanics.

Derive only the traits a type needs. Use `#[must_use]` for query values where
ignoring the result is likely a mistake. Use explicit struct fields where that
matches the reference code and formatter. Do not add clever indirection to save
one straightforward expression.

### Use Typed, Contextual Errors

Each crate has one public error enum. Name it for what the crate operates on:
internally `Error`, exported as `TaskError`, `BotError` and so on.
Rule violations, filesystem failures, and decoding failures are all variants of
that one enum. Do not split validation errors from operation errors into
separate public types, so callers import one error and match one enum.

Keep the enum organized by file. An enum's variants cannot span files, so they
stay together in `error/core.rs`. Behavior around them lives in sibling files as
`impl Error` blocks, one concern per file: classifying filesystem failures in
`files.rs`, building rule-violation errors in `validation.rs`. Do not name a
file `io.rs`, which reads as `std::io`. If one enum becomes unwieldy, nest a
private enum and wrap it in a transparent variant rather than exposing a second
public error.

Derive `thiserror::Error` and `miette::Diagnostic`. Diagnostic codes are
prefixed with the crate (`tasks::not_found`) and identify the variant, help
text tells the caller how to recover, and source errors preserve the cause.
Because the enum holds `io::Error` and similar, it cannot derive `Clone` or
`PartialEq`; tests assert with `matches!`.

Filesystem errors carry the affected path and operation context. Convert errors
at boundaries without throwing away useful causes inside the reusable crate.
Use descriptive variants instead of a generic string for every failure.

Each crate defines `pub type Result<T> = StdResult<T, Error>;` in `error/core.rs`
beside the enum, so signatures read `Result<T>` and never repeat the error type.
`__internal::prelude` exposes `Result` and `StdResult`; use `StdResult` on the
rare function that needs a different error type. The public `prelude` exposes a
descriptive alias, such as `TaskResult` or `BotResult`. Library code always
returns the typed `Result`, never `Box<dyn Error>` or `miette::Result`. Binaries
and framework adapters convert to `miette::Report` at the boundary; do not
define a `Report` alias, because it would only rename miette's type.

### Preserve Record Integrity

Validate IDs before constructing paths. Validate requests before writing. Keep
schema versions explicit and check decoded records, including filename/ID
agreement. Report damaged records by path rather than silently skipping them.

Write complete records to exclusively created hidden temporary files. Publish
new records without replacing existing records. Distinguish publication from
cleanup: a cleanup failure after successful publication must not claim that
nothing was stored. Never delete another operation's files.

Follow the guarantee required by the operation: editable setup replacement and
immutable task creation have different publication semantics. Do not claim crash
durability merely because publication is atomic.

### Document Behavior and Limits

Use `//!` for module responsibilities and `///` for public types, fields, and
operations. Explain invariants, side effects, failure behavior, and limitations.
Comments should explain why, not narrate obvious syntax. Keep documentation
claims aligned with implemented behavior.

### Test by Concern

Follow `tasks/tests/store/main.rs`: one integration-test target split into
`create`, `listing`, `validation`, `corruption`, and `concurrency` files with a
shared `common` helper. Use isolated temporary stores, synthetic data, and
cleanup limited to resources the test owns.

Test public behavior and failure guarantees: round trips, duplicate protection,
malformed records, deterministic listing, and concurrent publication. Keep small
unit tests beside private helpers when appropriate. Never use personal records
or the owner's actual store as automated fixtures.

Define each test target's shared imports as `pub mod prelude` in its `main.rs`: re-export `common::*`, the crate's
public `prelude`, and the `std` items the tests share. Every file in the target, `common.rs` included, begins with
`use super::prelude::*;`. Check API paths at each intended module, internal-prelude, public-prelude, and crate-root
scope.

Unit tests beside private helpers use `use super::*;`, since private items are
not in the crate prelude. Test-only shared imports belong in
`__internal::prelude` behind `#[cfg(test)]`.

### Formatting and Checks

The repository's `.rustfmt.toml` is authoritative for mechanical formatting:
two-space indentation, 120-column maximum, and vertical grouped imports.
Options left commented out in that file are not requirements; they use the
pinned formatter's defaults. Use the declared Nix environment and formatter
rather than hand-normalising style differently.

Run focused tests and workspace Clippy as appropriate. Report actual commands
and outcomes; compilation, HTTP checks, browser acceptance, and deployment are
separate evidence. Contributors and coding agents should read this guide before
new work and preserve the owner's existing changes.
