# Agent Instructions

Before changing code, load the rules for the task's languages from Source of Truth. The vault entries are standing
constraints for their scopes; use them alongside the user's instructions and the repository's existing conventions.

1. Use the Source of Truth broker's `bm_search` to find rules by language and scope, then use `bm_read` to load the
   applicable entries. The broker exposes search and read, not an area or scope filter, so inspect each result's
   frontmatter before applying it. Rule IDs are not necessarily readable identifiers: search for an ID, then pass
   the matching result's path to `bm_read`.
2. For Rust, read `public/rules/rust/core.md` first. Use its rule IDs and each entry's `summary` and `scope` to choose
   the full rules relevant to the work, then read those rules. The SOT macro rule applies only to this project and
   relevant macro work; a path match alone does not establish project identity.
3. If the broker is unavailable or its index does not contain a needed rule, read the corresponding files under
   `library/public/rules/` in this checkout. The checkout is the sample vault for a fresh clone. Do not change the
   selected vault, connection settings, or index to work around a missing rule without the owner's direction.

Read rule text as published; do not rewrite it for delivery. Follow `documentation/agent-access.md` for broker setup
and `documentation/schema.md` for entry semantics. Nix has one owner-provided seed rule. The Nix and shell guides are
otherwise empty; do not infer additional owner rules from them.

Before reporting code complete, run the applicable build, behavior tests, formatter, and Clippy in the declared
environment. Confirm that the intended formatter configuration applies, including when working in a throwaway crate;
report any check that could not run or failed.

For a new Rust library crate, generate rustdoc JSON with private items using the pinned toolchain and run both
`build/check-error-exports.py` and `build/check-rust-public-prelude.py` against it. Review any import exception against
the published rule and give its reason; a checker cannot establish whether the exception is justified.
