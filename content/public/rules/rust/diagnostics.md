---
id: rule-rust-diagnostics
type: rule
title: Rust diagnostics
created: 2026-12-13
modified: 2026-12-13
author: manual
source_tool: manual
visibility: public
lifecycle: active
tags: [rust, rules]
scope: {languages: [rust]}
summary: Carry causes, codes, and source spans in miette errors.
always: false
version: 1
---

Errors carry their cause and location, not a description of them.

Never build an error from a formatted or stringified error (`format!("{error}")`, `error.to_string()`). Wrap it in a
variant with `#[source]`. Add `#[diagnostic_source]` when the source is itself a `Diagnostic`. A variant using
`#[error(transparent)]` over a `Diagnostic` also needs `#[diagnostic(transparent)]`, or its labels are lost.

Put context in typed fields (operation, path, command), not message strings. A `{name}` in a plain string literal is
never formatted. Do not add blanket `#[from]` conversions that attach generic context.

Text the program parsed (TOML, JSON, frontmatter) is attached as `#[source_code]` (a `NamedSource` with the file path)
with a `#[label]` `SourceSpan` where the parser reports a location. Use `#[related]` for several problems in one text
and `with_source_code` when the span is known before the text. Problems collected with `#[related]` are a private type
reached through a variant of the crate's one public error.

Libraries return their typed `Error`. `Report`, `miette!`, `bail!`, `ensure!`, `into_diagnostic`, and `wrap_err` belong
to binaries and adapters, where our own `Diagnostic` types convert with `?`. Only the top-level binary enables miette's
`fancy` feature. Strings are produced only at a process or protocol edge, by a miette report handler.

Make invalid states unrepresentable (enums, clap constraints, static regexes) instead of adding error variants.
