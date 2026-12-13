# Agent Instructions

Before changing code, load the rules for the task's languages from Source of Truth. The vault entries are standing
constraints for their scopes; use them alongside the user's instructions and the repository's existing conventions.

1. Use the Source of Truth broker's `bm_search` to find rules by language and scope, then use `bm_read` to load the
   applicable entries. Inspect each result's frontmatter before applying it. Rule IDs are not necessarily readable
   identifiers: pass the matching result's path to `bm_read`.
2. The broker also offers `sot_rules_select` for summary-first scoped selection. Use it only with the explicit project
   slug from trusted task or workspace context; do not infer project identity from paths. It returns summaries and
   paths from one archived vault snapshot. For each selected rule, call `bm_read` with `exact_source: true` and the
   returned `snapshot_commit` as `expected_snapshot_commit`. If the read reports that the snapshot changed, select
   again. Selection fails rather than returning a partial list when more than 50 rules match.
3. For Rust, read `public/rules/rust/core.md` first. Use its rule IDs and each entry's `summary` and `scope` to choose
   the full rules relevant to the work. The SOT macro rule applies only to this project and relevant macro work; a path
   match alone does not establish project identity.
4. If the broker is unavailable or its index does not contain a needed rule, read the corresponding files under
   `library/public/rules/` in this checkout. The checkout is the sample vault for a fresh clone. Do not change the
   selected vault, connection settings, or index to work around a missing rule without the owner's direction.

Read rule text as published; do not rewrite it for delivery. Follow `documentation/agent-access.md` for broker setup
and `documentation/schema.md` for entry semantics. Nix has one owner-provided seed rule. The Nix and shell guides are
otherwise empty; do not infer additional owner rules from them.

## Scripting

This is a Rust project. Do not write, add, run, or depend on Python, including one-off helper scripts, data
munging, and throwaway checks. All scripting, checks, and automation are Rust-driven: use the `xtask` crate
(`cargo xtask <command>`), `build.rs`, a `[[bin]]` or example target, or tests. If a task seems to need a script,
write it in Rust. If an existing file, document, or CI step references a Python script, treat that as a defect to
port to Rust, not a tool to run. If a Rust replacement for a required check does not exist yet, report that and
propose or implement the port; do not fall back to Python.

## Logging

Use `tracing` macros (`trace!`, `debug!`, `info!`, `warn!`, `error!`) for all diagnostic output in Rust code.
Do not use `println!` or `eprintln!` for application diagnostics; these bypass structured logging and are
incompatible with the broker's tracing subscriber setup. Existing `println!`/`eprintln!` calls in `controller/`
are a known defect to be migrated to `tracing` when touched.

## Secrets

Skills name secrets, never hold them. A skill's `secrets` frontmatter field lists secret identifiers
(environment variable names or secret-store keys), never values. Secret values must never appear in:
- Any vault entry, at any visibility level
- Skill metadata (title, description, companion, or any frontmatter field)
- Commit messages, Git history, or generated documentation
- Logs, diagnostics, session transcripts, prompts, or task checkpoints

The broker and materializer do not resolve secret identifiers or inject values. Only a configured secret store
outside the vault may supply values at run time. Never interpolate secret values into `tracing` macros,
`println!`/`eprintln!`, error strings, or any diagnostic output.

## Error handling

Errors keep their source. Do not flatten an error into a string with `.map_err(|e| ...format!("{e}")...)`, `.map_err(|e| e.to_string())`, `miette!("{error}")`, or `err_ctx`. `clippy::map_err_ignore` does not catch these; review for them.

- Add context with `ResultExt::context` / `with_context` from `error.rs`, or a typed variant with a `#[source]` field.
- Add a typed variant when a caller could reasonably branch on the failure. Never add a `String`-only variant.
- Strings are produced only at the outermost boundary, by rendering the source chain with the `error.rs` reporter.
- Messages are formatted at the call site (`with_context(|| format!(..))`). A `{name}` inside a plain string literal is a bug.
- A repeated message belongs in one variant or helper, not copied between call sites.
- Justified exceptions (poisoned-lock guards, proc-macro spans) must be centralized and commented.

- Declare `miette` in the workspace without `fancy`; only the top-level binary crate enables it.
- A `#[error(transparent)]` wrapper of a Diagnostic also carries `#[diagnostic(transparent)]`.
- A `#[source]` whose type is a `Diagnostic` also carries `#[diagnostic_source]`.
- Remove blanket `#[from]` conversions that attach generic context; require explicit context.
- Text the code parsed (TOML, JSON, frontmatter) is carried as `#[source_code]` with a `#[label]` span.
- Captured process output may be a `String` field. An error converted to a `String` may not.

## Verification

Before reporting code complete, run the applicable build, behavior tests, formatter, and Clippy in the declared
environment. Confirm that the intended formatter configuration applies, including when working in a throwaway crate;
report any check that could not run or failed.

For a new Rust library crate, generate rustdoc JSON with private items using the pinned toolchain and run
`cargo xtask check-error-exports`, `cargo xtask check-rust-public-prelude`, and `cargo xtask check-rust-entry-points`
against it. Review any import exception against the published rule and give its reason; a checker cannot establish
whether the exception is justified. Include tests that exercise the intended module, internal-prelude, public-prelude,
and crate-root API paths as the testing rule requires. Run Clippy with `-D clippy::map_err_ignore` and test that
available underlying errors remain accessible as sources. Review justified exceptions; the lint does not detect every
way an error source can be lost. Review implementation files for qualified dependency paths that bypass the crate
prelude, and check the public prelude's contextual error, report, and result names. See
`documentation/rust-path-review.md` for a supplemental Clippy check. Run `cargo rustc --lib -- -D missing_docs` to
check public documentation. Keep module helper preludes crate-private and exercise their paths in crate-local tests.

For the Rust testing rule, also review the test target's shared `common` helper and prelude. The imports rule calls for
grouped imports and re-exports; the authoritative pinned formatter collapses single-item groups, so accept its output.
These details are not covered by the rustdoc checkers.
