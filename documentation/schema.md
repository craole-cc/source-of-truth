# Entry Schema

## Purpose

This schema defines the contract for entries in the vault. The validator at
`.build/validate-vault.sh` enforces the mechanical rules. Plain Markdown files
with YAML frontmatter under `library/` are the only source of truth; Git
provides their history.

## Entry Types

The Phase 1 set is closed. Adding a type requires editing this document.

| Type | Definition | Typical directory |
|------|------------|-------------------|
| `fact` | A recorded assertion about the world. | `library/entries/facts/` |
| `preference` | A recorded choice or preferred way of working. | `library/entries/preferences/` |
| `decision` | A choice made with its context and rationale. | `library/entries/decisions/` |
| `project` | A body of work tracked as a project. | `library/entries/projects/` |
| `person` | A record about a person. | `library/entries/people/` |
| `procedure` | Steps for carrying out a task. | `library/entries/procedures/` |

## Required Frontmatter Fields

Every entry has YAML frontmatter. Dates use `YYYY-MM-DD`; timestamps use RFC
3339. Optional fields may be omitted.

| Field | Type | Required | Allowed values and meaning |
|-------|------|----------|----------------------------|
| `id` | string | Yes | A stable `type-slug` identifier (for example, `decision-use-markdown`), lowercase and hyphen-separated; unique across the entire vault. |
| `type` | string | Yes | One of the six entry types above. |
| `title` | string | Yes | Human-readable title. |
| `created` | date | Yes | Date the entry was created. |
| `modified` | date | Yes | Date the entry was last changed. |
| `author` | string | Yes | Human identifier or agent identifier: `cursor`, `claude-code`, `codex`, `hermes`, `pi`, or `manual`. |
| `source_tool` | string | Yes | Human identifier or agent identifier: `cursor`, `claude-code`, `codex`, `hermes`, `pi`, or `manual`. |
| `visibility` | string | Yes | `private`, `internal`, or `public`. |
| `lifecycle` | string | Yes | `draft`, `active`, `superseded`, or `expired`. |
| `tags` | array of strings | Yes | Tags describing the entry; may be empty. |
| `supersedes` | array of strings | No | IDs of entries this entry replaces. |
| `superseded_by` | string | No | ID of the entry that replaces this entry. |
| `expires` | date | No | Date after which the entry expires. |
| `confidence` | number | No | Inclusive range 0-1; used for agent-inferred entries. |
| `published` | array of mappings | No | Publication records; each contains `target` (string), `url` (URL string), `published_at` (RFC 3339 timestamp), and `source_version` (full 40-character Git commit hash at publish time). |

## Visibility

### Levels

| Level | Meaning and access | Publishing eligibility |
|-------|--------------------|------------------------|
| `private` | Restricted content; visible to anyone with repository access and to Basic Memory. | Not eligible. |
| `internal` | Content for repository users and agents, not public distribution. | Not eligible. |
| `public` | Content intended for public access; visible to repository users, agents, and web UI users when placed under `library/public/`. | Eligible, subject to lifecycle. |

NoteDiscovery sees `library/public/` only. `library/private/` is never exposed to the web UI. Basic Memory can index a
prepared, read-only mirror of committed vault content. Its project can include private entries, so restrict client
access accordingly. See [Agent Access](agent-access.md). Repository access equals full visibility. Only entries marked
`public` may be placed under
`library/public/`. An entry under `library/public/` must have `visibility: public`, and an entry marked
`visibility: public` that is intended for publication must live under `library/public/`. The validator enforces both
directions: NoteDiscovery mounts `library/public/`, so a mismatch could expose non-public content or hide public content
from the web UI.

### Operations

- **Repository access equals full visibility.** Anyone with access to the git remote can read `private/`, `internal/`,
  and `public/` entries. Grant repo access accordingly.
- **The web UI mounts `library/public/` only.** NoteDiscovery's notes directory must point at `library/public/`, never
  at `library/` or the repository root. Verify the mount path before deploying.
- **The web UI password gates the browser, not git.** A collaborator with the NoteDiscovery password sees `public/`
  entries; a collaborator with repository access sees everything. These are separate access planes.
- **Run the validator before publishing.** `.build/validate-vault.sh` enforces that placement and visibility agree. A
  `public` entry outside `library/public/`, or a non-`public` entry inside it, is a violation.

## Lifecycle States

| State | Meaning | Current retrieval by agents | Publishing |
|-------|---------|-----------------------------|------------|
| `draft` | In preparation or awaiting confirmation. | No. | No. |
| `active` | Current and confirmed. | Yes. | Eligible if public. |
| `superseded` | Replaced by a later entry. | No. | No. |
| `expired` | No longer current. | No. | No. |

Draft entries created by an agent require human confirmation before becoming
`active`. Non-current entries may still be retrieved as historical context.
An entry may supersede many older entries but is superseded by at most one:
`supersedes` is an array and `superseded_by` is a single value; this is
intentional, and cycles are invalid.

## File Naming Convention

Use `YYYY-MM-DD-slug.md` for dated entries such as decisions and facts, and
`slug.md` for stable entries such as people, procedures, and projects.
Directories provide the namespace, while readable names make entries easy to
find. Filenames must not be auto-suffixed with IDs.

These slug conventions apply to entries created by agents and tools. In NoteDiscovery, the dialog's single name field
supplies both the title and filename, so UI-created files in `library/public/` may contain spaces and capitals.

## Example

```markdown
---
id: decision-use-markdown
type: decision
title: Use Markdown for the vault
created: 2026-11-28
modified: 2026-11-28
author: manual
source_tool: manual
visibility: public
lifecycle: active
tags: [storage, architecture]
published:
  - target: google-docs
    url: https://docs.google.com/document/d/example
    published_at: 2026-11-28T12:00:00Z
    source_version: 0123456789abcdef0123456789abcdef01234567
---

- [decision] Store canonical entries as Markdown with YAML frontmatter.
- [decision] Use Git for history.
- relates_to [[canonical-store]]
```

## What This Schema Does Not Cover

- Conversation transcripts.
- Binary blobs.
- Secrets, including keys, tokens, and credentials.
- Derived indexes and temporary tool state. Configure these outside `library/`; they are not canonical vault content.
