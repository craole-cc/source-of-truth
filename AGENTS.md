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

Before reporting code complete, run the applicable build, behavior tests, formatter, and Clippy in the declared
environment. Confirm that the intended formatter configuration applies, including when working in a throwaway crate;
report any check that could not run or failed.

For a new Rust library crate, generate rustdoc JSON with private items using the pinned toolchain and run
`build/check-error-exports.py`, `build/check-rust-public-prelude.py`, and `build/check-rust-entry-points.py` against it.
Review any import exception against the published rule and give its reason; a checker cannot establish whether the
exception is justified. Include tests that exercise the intended module, internal-prelude, public-prelude, and
crate-root API paths as the testing rule requires. Run Clippy with `-D clippy::map_err_ignore` and test that available
underlying errors remain accessible as sources. Review justified exceptions; the lint does not detect every way an
error source can be lost. Review implementation files for qualified dependency paths that bypass the crate prelude,
and check the public prelude's contextual error, report, and result names. See `documentation/rust-path-review.md` for
a supplemental Clippy check. Run `cargo rustc --lib -- -D missing_docs` to check public documentation. Keep module
helper preludes crate-private and exercise their paths in crate-local tests.
For the Rust testing rule, also review the test target's shared `common` helper and prelude. The imports rule calls for
grouped imports and re-exports; the authoritative pinned formatter collapses single-item groups, so accept its output.
These details are not covered by the rustdoc checkers.
