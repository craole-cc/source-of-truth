---
id: rule-rust-prelude-macros
type: rule
title: Rust prelude macros
created: 2026-12-01
modified: 2026-12-15
author: manual
source_tool: codex
visibility: internal
lifecycle: active
tags: [rust, rules]
scope: {projects: [source-of-truth], languages: [rust]}
summary: Use SOT macro support for the export tree.
always: false
version: 3
---

These project-specific instructions apply to the Source of Truth repository. Use the trusted project slug when
selecting this rule; do not infer project identity from a path match.

Apply this rule when creating or changing workspace Rust module and prelude hierarchies, including crates outside
`macros/`. Preserve existing public paths when introducing or changing the generated export tree. The macro machinery
does not replace the import and prelude rules; it implements the applicable export hierarchy.

Use `#[sot_macros::prelude(...)]` for one inline module. Use `sot_macros::export_tree!` for a hierarchy of native
modules. Both forms leave ordinary Rust items visible to rustfmt.

Import `sot_macros::export_module` through the crate-root internal prelude. Declare `sot_macros::export_tree!` once at
the crate root. Each participating source file calls `export_module!` with its path in the tree, such as
`export_module!(content::app)`. The crate-root internal prelude calls `export_module!(crate, internal)`.
Rust loads the modules through ordinary `mod` declarations. The generator uses the pinned nightly toolchain to track
the source files and directories it inspects.

The procedural macro crate keeps its error types and shared diagnostic handling in `error.rs`.
Its `thiserror` enum wraps `syn::Error` in `Error::Macro` so compiler diagnostics retain the original source spans.

With `overrides { ... }`, native `pub mod` declarations supply the hierarchy. A module joins the export tree
through one unconditional, top-level `export_module!(module_path)` hook. Discovery follows participating parents
and skips modules without a hook. List only changes to the defaults in `overrides`, or use `overrides {}` when
there are none.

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

Keep the crate root's public re-exports available when moving implementation into modules. Follow the workspace's
`.rustfmt.toml` for formatting.

For working examples, see `macros/declarative/tests/native_hierarchy/` for a native export tree and its API paths,
`interfaces/web/topcoat/src/lib.rs` for `merge = true`, and `interfaces/web/shared/src/content/app.rs` for the inline
attribute form. Examples illustrate macro use; review them against the current rules rather than assuming every
existing import or implementation detail conforms.
