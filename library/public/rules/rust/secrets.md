---
id: rule-rust-secrets
type: rule
title: Rust secrets
created: 2026-12-03
modified: 2026-12-03
author: manual
source_tool: codex
visibility: public
lifecycle: active
tags: [rust, rules, secrets]
scope: {languages: [rust]}
summary: Skills name secrets, never hold them; secret values never enter vault entries or logs.
always: false
version: 1
---

A skill's `secrets` frontmatter field names secret identifiers — environment variable names or secret-store keys. It must never contain secret values.

The selector and validator reject active skills whose `title` or `description` contain secret-like values (private-key headers, GitHub tokens, GitLab personal access tokens, and similar patterns). They also require every skill to declare `tools`, `agents`, and `secrets` as string lists; an empty `secrets: []` is valid when a skill needs no secrets.

Secret values must never appear in:
- Any vault entry, at any visibility level
- Skill metadata (title, description, companion, or any frontmatter field)
- Commit messages, Git history, or generated documentation
- Logs, diagnostics, session transcripts, prompts, or task checkpoints

The broker and the local materializer do not resolve secret identifiers, connect to a secret store, or inject values into agents or tools. A skill listing or read therefore grants no secret access. Only a configured secret store outside the vault may supply values at run time, and only for identifiers the selected skill has declared.

When logging diagnostics, prefer `tracing` macros (`trace!`, `debug!`, `info!`, `warn!`, `error!`). Do not interpolate secret values into log messages, error strings, or `println!`/`eprintln!` output. Prefer `warn!`/`error!` for recoverable failures and `error!` for terminal errors, but never include a secret value in any diagnostic.
