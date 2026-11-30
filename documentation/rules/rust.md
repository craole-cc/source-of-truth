# Rust style

Keep crate roots small. `lib.rs` and `main.rs` declare modules, arrange imports and re-exports, and define preludes. Put
implementation and tests in focused modules. A binary can import its `main` function from its implementation module.

## Errors

Give each crate its own `Error` and `Result` types in `error.rs`. Use `thiserror` for error definitions and `miette` for
diagnostics. Include useful context in error variants and preserve the underlying source when available. Library crates
re-export their `Error` and `Result` at the crate root.

## Preludes and exports

Define a public `prelude` module in library crates. Place shared crate imports in its `pub(crate) mod internal` and
import them with `prelude::internal::*` (or `crate::prelude::internal::*`). Crate modules use this internal prelude;
consumers import the descriptive exports with `<crate>::prelude::*`. Keep contextual names such as `Error` and `Result`
at the crate root, and re-export them directly from the public prelude with short descriptive aliases such as `CfgError`
and `CfgResult`, so callers can combine imports. Keep shared and test imports centralised in the prelude. Binary crates
can use a private `prelude` module with a crate-visible `internal` submodule. A module tree can also define its own
internal prelude that extends the crate prelude with local imports. An `external::prelude` layer is not required.

### Attribute-generated module exports

Use `#[sot_exports::prelude]` on an inline module when a module needs normalized public aliases. The annotated module
and its items remain in place, so rustfmt formats the complete module body and callers keep the raw module paths.
Only items declared with plain `pub` are collected automatically; private and restricted-visibility items are left
alone. Private imports remain available to the module's items.

```rust
#[sot_exports::prelude(prefix = "app", suffix = "content")]
pub mod values {
  use std::string::String;

  pub const TITLE: &str = "Source of Truth";

  pub struct Example {
    pub name: String,
  }

  pub enum State {
    Ready,
  }

  pub type ExampleAlias = Example;

  pub fn example() -> &'static str {
    TITLE
  }

  fn helper() -> bool {
    true
  }
}
```

Constants use shouty snake case, types use Pascal case, and functions use snake case. Prefix and suffix text is joined
with the original name before case conversion. For example, `TITLE`, `Example`, and `example` above become
`APP_TITLE_CONTENT`, `AppExampleContent`, and `app_example_content` in `values::prelude`. The original public items stay
available at `values::TITLE`, `values::Example`, and `values::example`; the internal compatibility path
`values::__internal::prelude::TITLE` retains the source name.

Use `exports(Source as Alias, ...)` for public names whose kind cannot be inferred. Each entry creates one exact alias
and bypasses prefix and suffix conversion. This is intended for known macro-generated names and selected imports. The
attribute does not inspect names brought in by glob or grouped imports, or names produced by an item macro, and it does
not verify that an explicit list covers every name from those forms. Treat the list as a hand-written selection; use
ordinary Rust re-exports outside the annotated module for complex imports or multiple opaque macros. A public form
without an explicit export produces a diagnostic. The macro rejects detected collisions between aliases in the same
Rust namespace.

The macro copies `cfg` and conditional `cfg` clauses from `cfg_attr` to generated exports. Other nested attributes,
such as `derive`, stay on the original item and are not copied onto a `pub use`. An explicit entry may carry its own
condition, for example `exports(#[cfg(feature = "extra")] Generated as ExtraGenerated)`. Rustc reports a collision if
conditional aliases are active together.

The attribute lives in the separate `sot-exports` proc-macro crate. `sot-macros` remains a regular library crate for its
logging macros and existing `macro_rules!` compatibility exports.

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

### Make Imports and Exports Deliberate

Use a crate-level `prelude::internal` module for shared implementation and test
imports. Implementation files normally begin with:

```rust
use crate::prelude::internal::*;
```

Binary crates use a private `prelude` module with a crate-visible `internal`
submodule. A feature subtree can define its own `prelude` with a crate-visible
`internal` submodule that extends the crate-level imports with names shared
only by that feature.

Keep implementation names contextual inside their owning feature: `Request`,
`Status`, `Store`, and error `Error`. Keep those contextual names at the crate
root, then export descriptive aliases directly from the public `prelude` so
consumers can combine equivalent concepts from different crates. Use one
public `prelude` with its crate-visible `internal` module; do not add separate
`internal::prelude` or `external::prelude` layers at any module level,
including compatibility forwarders. A feature subtree that needs local shared
imports puts them in its own `prelude::internal`. When migrating an existing
crate, move shared imports to `prelude::internal`, move consumer aliases to
`prelude`, and update its consumers and tests to use the direct paths. Keep one
implementation type: aliases point to it; do not add wrapper types only to
provide alternate public names.

For example, a task store keeps its short name in the owning crate and offers a
descriptive name at the public boundary:

```rust
pub use store::Store;

pub mod prelude {
  pub use crate::Store as TaskStore;
}
```

This supports `tasks::Store` and `tasks::prelude::TaskStore`. A consumer can
import `projects::prelude::ProjectStore` and `tasks::prelude::TaskStore`
together without a name collision. Keep contextual root names available and
use the direct public prelude for descriptive consumer names.

Group imports and re-exports in a single `use { ... };` or `pub use { ... };`
block. Put shared crate, dependency, standard-library, and test imports in
`prelude::internal`, using `#[cfg(test)]` for test-only items. Keep
implementation-only imports private; do not promote private implementation
details merely to shorten imports.

Prefer bringing the items used by an implementation fully into scope at the top, through the shared crate prelude,
rather than importing only a module and qualifying calls throughout the body. This applies to standard-library
functions, types, and traits as well as dependency items. When imported names clash, give them descriptive `as` aliases
and use those aliases in the implementation. Keep implementation-only imports private; this preference does not require
exporting every item from a dependency.

For example, import `std::fs::{canonicalize, create_dir_all, OpenOptions}` in the relevant prelude and use
`canonicalize(...)`, `create_dir_all(...)`, and `OpenOptions::new()` in leaf files, rather than `fs::canonicalize(...)`,
`fs::create_dir_all(...)`, and `fs::OpenOptions::new()`. Bring traits such as `std::io::Write` into scope for method
calls; alias a conflicting name, for example `std::io::Error as IoError`.

Keep imports at the top of the file or in the relevant module prelude, including platform- and feature-gated imports.
Put `#[cfg(...)]` on a separate import statement with a condition matching its uses; do not place the attribute inside a
grouped import tree. Use descriptive `as` aliases when names clash or clarify platform-specific meaning, such as
`unix_symlink`. Prefer this arrangement over repeated qualified paths or function-local imports. Keep a local import or
qualified path when the narrower scope or explicit qualification materially improves clarity.

```rust
#[cfg(unix)]
use std::os::unix::fs::symlink as unix_symlink;
```

Refer to a module named `core` as `self::core` in `pub use`, so it can never be
read as the built-in `core` crate. Keep the shared implementation prelude
crate-visible and the consumer-facing prelude public. Re-export errors there
with a short descriptive alias.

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
`prelude::internal` exposes `Result` and `StdResult`; use `StdResult` on the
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

### Test By Concern

Follow `tasks/tests/store/main.rs`: one integration-test target split into
`create`, `listing`, `validation`, `corruption`, and `concurrency` files with a
shared `common` helper. Use isolated temporary stores, synthetic data, and
cleanup limited to resources the test owns.

Test public behavior and failure guarantees: round trips, duplicate protection,
malformed records, deterministic listing, and concurrent publication. Keep small
unit tests beside private helpers when appropriate. Never use personal records
or the owner's actual store as automated fixtures.

Define each test target's shared imports as `pub mod prelude` in its `main.rs`:
re-export `common::*`, the crate's public `prelude`, and the `std` items the
tests share. Every file in the target, `common.rs` included, begins with
`use super::prelude::*;`. Keep API probes on the crate root's contextual names
and the direct public prelude; do not assert or depend on removed legacy layers.

Unit tests beside private helpers use `use super::*;`, since private items are
not in the crate prelude. Test-only shared imports belong in
`prelude::internal` behind `#[cfg(test)]`.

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
