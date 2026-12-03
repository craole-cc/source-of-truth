# Rule Selection

`build/select-rules.py` is a local selector. It selects active rule entries from a vault checkout for one task context
and returns rule IDs, summaries, and vault-relative paths. It is not exposed through the MCP broker, so it does not
filter broker responses automatically. When using a live broker, search for each selected rule ID and pass the matching
result's path to `bm_read`. The selector does not infer project identity from a filesystem path, repository name, or
rule content.

Always pass the project slug supplied by trusted task or workspace configuration:

```sh
python3 build/select-rules.py \
  --vault-root /path/to/vault \
  --project source-of-truth \
  --language rust \
  --path macros/procedural/src/lib.rs
```

The project slug is required and comes from trusted task or workspace configuration. A rule with `scope.projects`
matches only when the supplied slug is an exact member. Scope dimensions are combined with AND; entries in one dimension
are alternatives. If a rule declares a language, path, or task scope and the corresponding context argument is absent,
that rule does not match. `*` matches within one path component; `**` crosses path separators.

Path-scoped rules without `projects` remain generic. A trusted registry at `build/rule-projects.json` supplies project
restrictions for legacy rules whose metadata predates project identity. `rule-rust-prelude-macros` is explicitly mapped
to `source-of-truth` there, so the selector excludes it for other project identities without inferring its intent from
the rule text or path. New project-specific rules should declare `scope.projects` directly. Conflicts between the
registry and `scope.projects` stop selection. The selector never edits rule entries.

The output is JSON, for example:

```json
[
  {
    "id": "rule-rust-prelude-macros",
    "path": "public/rules/rust/prelude-macros.md",
    "summary": "Use SOT macro support for the export tree."
  }
]
```

Invalid scopes stop selection with an error so callers do not silently receive a partial rule set.
