---
id: fact-rule-selection
type: fact
title: Rule Selection
created: 2026-12-15
modified: 2026-12-15
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [documentation]
---

# Rule Selection

Use the broker's `rules_select` tool to select active rule summaries from the same pinned, pristine source snapshot
used by `bm_read exact_source`. The selector reads only `<visibility>/rules/` entries from the archived vault. It does
not search Basic Memory's normalized mirror or the current checkout. Its result contains matching rule IDs, paths, and
one-line summaries, plus the `snapshot_commit` used for selection. Rule bodies are delivered separately through
`bm_read`.

Pass the project slug supplied by trusted task or workspace context. Do not derive it from the filesystem path,
repository name, or rule content:

```json
{
  "project": "source-of-truth",
  "language": "rust",
  "path": "macros/procedural/src/lib.rs"
}
```

The `project` field is required. `language`, `path`, and `task` are optional, but a rule that declares a dimension only
matches when that context is supplied. Dimensions combine with AND; values within one list are alternatives. Project
slugs in `scope.projects` compare exactly. Rules without `projects` remain generic across projects. The trusted
`build/rule-projects.json` map confines legacy project-specific rules whose scope metadata predates project identity.
New project-specific rules should declare `scope.projects` directly. Conflicts between the registry and rule metadata
stop selection. Path patterns match `*` within one path component and `**` across path separators.

The tool returns at most 50 summaries and caps the serialized MCP `result` value at 8,192 UTF-8 bytes. The measured
value includes both the human-readable summary text and structured rule summaries, but excludes the JSON-RPC envelope
and request ID. If either limit is exceeded, the broker returns an error with no partial list; narrow the language,
path, or task scope only when that still selects every rule needed for the work. It scans no more than 2,048 filesystem
entries, reads at most 64 KiB of each frontmatter, rejects symlinks, and stops after five seconds. Summaries over 512
UTF-8 bytes and malformed active rules fail closed. These limits keep summary delivery bounded while leaving the
archived source untouched.

For each returned path, load the original Markdown source with `bm_read`:

```json
{
  "identifier": "internal/rules/source-of-truth/prelude-macros.md",
  "exact_source": true,
  "expected_snapshot_commit": "<snapshot_commit from rules_select>"
}
```

The exact read includes the source SHA-256. If the active snapshot changes after selection, the read fails; run
`rules_select` again and use the new commit. The owner broker uses the Rust `select-rules` executable; external
agents should use the broker tool so selection remains bound to the archived snapshot and its visibility boundary.
Public session catalog preparation still uses the legacy Python helper.
