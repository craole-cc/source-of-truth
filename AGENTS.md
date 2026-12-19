# Agent Instructions

The Source of Truth vault is authoritative for how to work in this repository. This file only says how to load it.
Use the loaded rules alongside the user's instructions and the repository's existing conventions. Read rule text as
published; do not rewrite it for delivery.

1. Use the broker's `bm_search` to find rules by language and scope, then `bm_read` with the matching result's path.
   Inspect each result's frontmatter before applying it. Rule IDs are not necessarily readable identifiers.
2. For this repository, call `rules_select` with the project slug `source-of-truth`. Use only that explicit slug;
   do not infer project identity from paths. For each selected rule, call `bm_read` with `exact_source: true` and the
   returned `snapshot_commit` as `expected_snapshot_commit`. If the snapshot changed, select again. Selection fails
   when more than 50 rules match.
3. For Rust, read [Rust Core Rules](notes/public/rules/rust/core.md) first and follow its rule IDs.
4. If the broker is unavailable or its index lacks a needed rule, read the files under `notes/public/rules/` in
   this checkout, which is the sample vault for a fresh clone. Do not change the selected vault, connection settings,
   or index to work around a missing rule without the owner's direction.

- Project rules live in [SOT Project Rules](notes/internal/rules/source-of-truth).
- Broker setup: [agent-access.md](notes/internal/docs/agent-access.md).
- Entry semantics: [schema](notes/internal/docs/schema.md).
