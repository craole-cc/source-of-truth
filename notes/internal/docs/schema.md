---
id: fact-entry-schema
type: fact
title: Entry Schema
created: 2026-12-15
modified: 2026-12-15
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [documentation]
---

# Entry Schema

## Purpose

This schema defines the contract for entries in the vault. The validator behind
`cargo run -p xtask --bin validate-vault` enforces the mechanical rules. Plain Markdown files
with YAML frontmatter under `notes/` are the only source of truth; Git
provides their history.

## Entry Types

Adding a type requires editing this document and the validator.

| Type | Definition | Typical directory |
|------|------------|-------------------|
| `fact` | A recorded assertion about the world. | `<visibility>/memory/facts/` |
| `preference` | A recorded choice or preferred way of working. | `<visibility>/memory/preferences/` |
| `decision` | A choice made with its context and rationale. | `<visibility>/memory/decisions/` |
| `project` | A body of work tracked as a project. | `<visibility>/memory/projects/` |
| `person` | A record about a person. | `<visibility>/memory/people/` |
| `procedure` | Steps for carrying out a task. | `<visibility>/memory/procedures/` |
| `rule` | A standing constraint for a defined scope. | `<visibility>/rules/` |
| `skill` | Reusable instructions for an agent capability. | `<visibility>/skills/` |

## Required Frontmatter Fields

Every entry has YAML frontmatter. Dates use `YYYY-MM-DD`; timestamps use RFC
3339. Optional fields may be omitted.

| Field | Type | Required | Allowed values and meaning |
|-------|------|----------|----------------------------|
| `id` | string | Yes | A stable `type-slug` identifier (for example, `decision-use-markdown`), lowercase and hyphen-separated; unique across the entire vault. |
| `type` | string | Yes | One of the seven entry types above. |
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

## Rule Fields

Rules require a non-empty one-line `summary`, a `scope` mapping, and a positive integer `version`. The scope may
contain `languages`, `paths`, `tasks`, and `projects` string lists. A `projects` list contains stable lowercase,
hyphen-separated project slugs and matches only an explicitly supplied project identity. Rules without `projects`
remain applicable across projects when their other dimensions match. A trusted project map can add project restrictions
to legacy rules while their metadata is being migrated. All supplied scope dimensions must match; values within each
list are alternatives. A missing task, language, or path context does not match a rule that declares that dimension.
The optional `always` boolean defaults to false, and `enforced_by` may list existing mechanical checks. Rules live
under `<visibility>/rules/`; memory entries live under `<visibility>/memory/`. The frontmatter validator checks
supported scope shapes, but does not fully validate nested YAML structures or detect every secret. Never
put secrets in entries. See [Rule Selection](rule-selection.md) for the executable matching behavior.

## Skill Fields

Skills require a non-empty one-line `description`, string lists for `tools`, `agents`, and `secrets`, a positive integer
`version`, and a `status` of `draft`, `active`, or `deprecated`. The `secrets` list names environment variables or
secret-store keys only; it must not contain secret values. The broker does not resolve these identifiers or inject
values at runtime; see [Skill Secret Handoff](skills.md) for current behavior and future runtime requirements. A skill
may set `companion` to the ID of a private skill. When that target is present in the selected vault, the validator
requires its type to be `skill` and its visibility to be `private`. An unresolved ID is allowed so a public-only vault
can retain the reference without carrying private content; this means validation of a partial vault cannot prove the
target exists or is private. When the private skill is present, validation rejects a public skill whose body or bundle
sidecar contains the companion's exact full body after line-ending normalization and removal of surrounding line breaks.
It also reports an exact contiguous excerpt of at least 160 normalized bytes for owner review. Comparison applies when a
resolved private body contains at least 80 normalized bytes and no more than 65,536 bytes as stored; a public skill that
references a larger private body fails validation with a generic diagnostic. Public files are scanned in bounded chunks,
with matching work linear in the scanned bytes and bounded by the private-body size limit. Empty and shorter private
bodies remain valid but are not compared. Bodies from 80 through 159 bytes can still trigger the full-body rule. The
check does not print private text. Generic shared boilerplate can trigger an excerpt report; review the public and
private entries, then move common instructions into a separately public source or remove the disclosure before
validation. It does not detect excerpts shorter than 160 bytes, paraphrases, reordered or edited text, or content in
public skills without a resolved companion. A reference does not make private content public. The validator checks entry
metadata and some known credential patterns; it cannot reliably distinguish arbitrary secret names from secret values or
detect every secret. YAML null, boolean, and numeric scalars in skill string lists must be quoted to remain strings.
Never put secrets in entries. Skills live under `<visibility>/skills/`.

### Owner Review Of Public References

Before publishing a public entry that references a private entry, the owner reviews its ID, title, reference, other
metadata and body against the private source. For a skill bundle, the review includes its description, companion ID
and every sidecar. The review checks for sensitive names or values and private content, including short or paraphrased
excerpts that the validator cannot detect. The owner records the reviewed revision and decision with the publication
review. Run the validator as well; neither its pass nor a reference authorizes disclosure. Repeat this review whenever
the public material or referenced private content changes in a way that could affect disclosure. For a public-only
vault with an unresolved reference, the owner must review against the private source before publication.

The owner accepted this review plus the documented detection limits as the Phase 5 validator acceptance boundary on
2026-12-10. This is a review obligation, not a guarantee that automated scanning detects all sensitive material.

### Skill Bundles

The validator accepts a bundle at `<visibility>/skills/<name>/SKILL.md` alongside legacy standalone skill files. The
bundle directory and frontmatter `name` must use the Agent Skills lowercase name format and match exactly. The
frontmatter contains `name`, `description`, and `metadata.sot`; the `sot` value is a single-quoted YAML string
containing JSON for a SOT skill record. The supported required record fields are the skill fields listed above and the
common required entry fields. Supported optional record fields are `companion`, `supersedes`, `superseded_by`,
`expires`, `confidence`, and `published`. Unknown SOT record keys are rejected. Publication records are checked for
their required keys and string values; `url` must be an absolute URL, `published_at` must be RFC 3339, and
`source_version` must be a 40-character lowercase Git hash. These checks validate syntax and do not test URL
reachability.
The top-level Agent Skills `description` supplies the skill description. Supported
Agent Skills frontmatter fields are `name`, `description`, `license`, `compatibility`, `allowed-tools`, `argument-hint`,
`user-invocable`, `disable-model-invocation`, `context`, and the `metadata.sot` mapping. This is a documented subset,
not full arbitrary YAML or full Agent Skills frontmatter support.

Sidecars are validated as regular files under the bundle, not as separate vault entries. The validator rejects symlinks,
special files, unsafe, percent-encoded, or non-NFC path components, nested `SKILL.md` files, bundle and standalone name
collisions, more than 512 files, more than 16 MiB of total file data, paths deeper than 16 components, paths over
1,024 UTF-8 bytes,
frontmatter over 65,536 bytes, and scans over five seconds. Known credential patterns are checked in every file without
printing matched content. The public projection selects a bundle's `SKILL.md` by its
`metadata.sot` record when the file sits exactly at `<visibility>/skills/<name>/SKILL.md`
and the record's `visibility` agrees with the directory; a misplaced record fails the
selection closed. The broker serves bundle manifests and sidecar reads from the verified
public snapshot. This validation slice does not validate arbitrary YAML forms beyond the
documented subset.

## Visibility

### Levels

| Level | Meaning and access | Publishing eligibility |
|-------|--------------------|------------------------|
| `private` | Owner only. The default when the field is absent. | Not eligible. |
| `internal` | The app's canonical docs (decisions, schema, architecture, help — §2.6) plus team-shared notes; collaborators signed in to the app, plus the owner. Never public distribution. | Not eligible. |
| `public` | The world: readable by anyone, authenticated or not, read-only. | Eligible, subject to lifecycle. |

Visibility is a strict enum in each entry's frontmatter and is the only source of truth.
Folders are organization, not access: any entry may live in any folder. The validator rejects
unknown values; a value that fails to parse is treated as `private` at runtime (fail closed).

### Two planes

- **Repository access equals full visibility.** Anyone with git access can read every entry at
  every level. Collaborators do not receive repository access; they use the app.
- **The API enforces visibility on every request** using the caller's principal (anonymous,
  session, or token). Anonymous callers can read `public` entries and nothing else, and cannot
  write at any level.
- **Published projections** (the NoteDiscovery mount, any public remote) are derived from the
  flag, never from folder names, and contain only validated `public` entries.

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
supplies both the title and filename, so UI-created files in `notes/public/` may contain spaces and capitals.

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
visibility: internal
lifecycle: active
tags: [storage, architecture]
---

- [decision] Store canonical entries as Markdown with YAML frontmatter.
- [decision] Use Git for history.
- relates_to [[canonical-store]]
```

## What This Schema Does Not Cover

- Conversation transcripts.
- Binary blobs.
- Secrets, including keys, tokens, and credentials.
- Derived indexes and temporary tool state. Configure these outside `notes/`; they are not canonical vault content.
