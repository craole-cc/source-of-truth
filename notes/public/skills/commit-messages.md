---
id: "skill-commit-messages"
type: "skill"
title: "commit-messages"
created: "2026-12-03"
modified: "2026-12-06"
author: "manual"
source_tool: "manual"
visibility: "public"
lifecycle: "active"
tags: []
description: "Conventions for git commit messages. Use when creating or amending commits."
tools: []
agents: []
secrets: []
version: 1
status: "active"
---

# Commit messages

- **Subject line:** Use the imperative mood ("Add feature" not "Added feature"), maximum 72 characters, no trailing
  period.
- **Body:** Focus on _why_ the change was made and the context, rather than summarising what the diff shows.
- **Granularity:** Keep commits atomic (one logical change per commit).
- **Security:** Never commit secrets, tokens, private keys, or generated credentials.
