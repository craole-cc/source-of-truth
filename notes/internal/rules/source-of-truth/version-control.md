---
id: rule-sot-version-control
type: rule
title: Source of Truth version control
created: 2026-12-15
modified: 2026-12-19
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [git, rules]
scope: {projects: [source-of-truth]}
summary: Stage explicit paths, one commit per step; the agent owns git management including pushes.
always: false
version: 2
---

Stage explicit paths and commit only your own changes, one commit per migration step. Never use `.commit` or `.mark`
(they stage everything and push). Git management belongs to the agent: commit and push your own changes as part of
landing the work. Leave existing uncommitted work untouched.
