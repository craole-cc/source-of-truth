---
id: rule-sot-secrets
type: rule
title: Source of Truth secrets
created: 2026-12-15
modified: 2026-12-15
author: codex
source_tool: codex
visibility: internal
lifecycle: active
tags: [rules, secrets]
scope: {projects: [source-of-truth]}
summary: Keep secret values out of vault entries and diagnostics.
always: false
version: 1
---

Skills name secrets, never hold them. A skill's `secrets` frontmatter field lists secret identifiers
(environment variable names or secret-store keys), never values. Secret values must never appear in:

- Any vault entry, at any visibility level
- Skill metadata (title, description, companion, or any frontmatter field)
- Commit messages, Git history, or generated documentation
- Logs, diagnostics, session transcripts, prompts, or task checkpoints

The broker and materializer do not resolve secret identifiers or inject values. Only a configured secret store
outside the vault may supply values at run time. Never interpolate secret values into `tracing` macros,
`println!`/`eprintln!`, error strings, or any diagnostic output.
