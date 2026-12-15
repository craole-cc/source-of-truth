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
   In this repository, select project `source-of-truth`; project-specific rules are in
   `library/public/rules/source-of-truth/`.
3. For Rust, read `public/rules/rust/core.md` first. Use its rule IDs and each entry's `summary` and `scope` to choose
   the full rules relevant to the work. The SOT macro rule applies to this project's Rust export hierarchies, including
   consuming crates outside `macros/`; a path match alone does not establish project identity.
4. If the broker is unavailable or its index does not contain a needed rule, read the corresponding files under
   `library/public/rules/` in this checkout. The checkout is the sample vault for a fresh clone. Do not change the
   selected vault, connection settings, or index to work around a missing rule without the owner's direction.

Read rule text as published; do not rewrite it for delivery. Follow `documentation/agent-access.md` for broker setup
and `documentation/schema.md` for entry semantics. Nix has one owner-provided seed rule. The Nix and shell guides are
otherwise empty; do not infer additional owner rules from them.

## Scripting

This is a Rust project. Do not write, add, run, or depend on Python in the project's own code, including one-off
helper scripts, data munging, and throwaway checks. New automation is Rust-driven: use the `xtask` crate
(`cargo xtask <command>`), `build.rs`, a `[[bin]]` or example target, or tests. The `xtask` crate and any other
tooling crate follow the same Rust rules as the rest of the workspace. Existing POSIX `build/*.sh` runners stay as thin
launchers; do not add logic to them. Third-party Python the project deploys as-is (NoteDiscovery and
`NOTEDISCOVERY_PYTHON`) is not ours to port.

If an existing file, document, or CI step references a project Python script, treat that as a defect to port to Rust,
not a tool to run. If a Rust replacement for a required check does not exist yet, report that the check could not run
and propose or implement the port; do not fall back to Python.

## Logging

Follow `rule-rust-readable-code` for `tracing` use. A tool's own output (for example the JSON `select-skills` prints
for its caller) is not a diagnostic. Errors leave `main` as a returned `miette::Result`, not through `eprintln!`.
Existing `println!` and `eprintln!` diagnostics in `controller/` are a known defect to migrate when touched.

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

Follow `rule-rust-error-module` and `rule-rust-diagnostics`. Project specifics:

- Declare `miette` in the workspace without `fancy`; only `interfaces/cli` enables it.
- Text attached to a diagnostic (`#[source_code]`) is a redacted copy: secret-like spans masked, offsets preserved.
- Snippets and labels never cross the public broker or MCP boundary; render only code and message there.
- A binary whose output another program reads installs a machine-readable miette handler, not the fancy one.
- The `macros/procedural` crate keeps `syn::Error` spans; see `rule-rust-prelude-macros`.
- `clippy::map_err_ignore` does not catch errors flattened into strings (`err_ctx`, `to_string`, `format!("{error}")`,
  `miette!("{error}")`). Review for them.

## Version control

Stage explicit paths and commit only your own changes, one commit per migration step. Never use `.commit` or `.mark`
(they stage everything and push). Do not push; the owner pushes. Leave existing uncommitted work untouched.

## Verification

Before reporting code complete, run the applicable build, behavior tests, formatter, and Clippy in the declared
environment. Confirm that the intended formatter configuration applies, including when working in a throwaway crate;
report any check that could not run or failed. A checker named below that has no Rust implementation yet counts as
unable to run; report it, do not substitute the Python original.

For a new Rust library crate, generate rustdoc JSON with private items using the pinned toolchain and run
`cargo run -p sot-xtask --bin check-error-exports --`, `cargo run -p sot-xtask --bin check-rust-public-prelude --`, and `cargo run -p sot-xtask --bin check-rust-entry-points --`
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
