---
id: rule-sot-version-control
type: rule
title: Source of Truth version control
created: 2026-12-15
modified: 2026-12-15
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [git, rules]
scope: {projects: [source-of-truth]}
summary: Stage explicit paths, one commit per step, never push.
always: false
version: 1
---

Stage explicit paths and commit only your own changes, one commit per migration step. Never use `.commit` or `.mark`
(they stage everything and push). Do not push; the owner pushes. Leave existing uncommitted work untouched.
