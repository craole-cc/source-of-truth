---
id: fact-skills
type: fact
title: Skill Access And Secret Handoff
created: 2026-12-15
modified: 2026-12-15
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [documentation]
---

# Skill Access And Secret Handoff

This document records the current broker behavior and the requirements for a future skill runtime. It does not define
a provider integration or claim that secret delivery is implemented. The proposed requirements below need owner review
before implementation.

## Current Behavior

A skill's `secrets` frontmatter field names environment variables or secret-store keys. It must not contain values.
The vault validator checks supported metadata shapes and some known credential patterns, but it cannot detect every
secret or determine whether an arbitrary string is a secret value. Keep secret values out of skill files, Git history,
fixtures, and generated documentation.

The owner-vault broker lists active public skill summaries with `skills_select`. It also lists active internal or
private standalone skill summaries through `owner_skills_select`, which requires one explicit visibility level.
Selected skill source is returned through `bm_read exact_source=true` pinned to the selector's snapshot commit; owner
skill exact reads revalidate that the path is active at the requested visibility. The public broker retains its
public-only selector and exact-read routes and does not expose either owner selector. The owner-vault broker also offers
`owner_skill_bundles_select`, requiring one explicit `internal` or `private` visibility; its complete manifest
returns `owner-skill://` resource URIs that can be read through `resources/read` (and inspected with `skills/get`).
Every owner bundle read revalidates the active visibility and snapshot. Public `skills/*` catalogs remain public-only,
and the public broker rejects owner-skill URIs. Neither broker resolves secret identifiers, connects to a secret store,
or injects values into an agent or tool. A skill listing or read therefore grants no secret access. The owner-vault
broker runs under the owning user's identity; all clients attached to it share that authority, so these tools do not
provide per-agent authorization or private isolation between agents.

## Skill Lifecycle

The owner accepted this review and revision process on 2026-12-10. Behavior evidence for individual skills remains a
separate acceptance requirement.

The skill schema has both the general `lifecycle` field and the skill-specific `status` field. The current selector
lists and permits exact reads only when both fields are `active`; drafts, deprecated skills, superseded entries, and
expired entries are omitted. Keep `lifecycle` for the record's general state and `status` for whether a skill is offered
for use: use `draft` while preparing a skill, `active` when a human has approved it for use, and `deprecated` when it
should no longer be offered. Changing `status` does not change the record's `lifecycle` automatically.

Standalone skill selection reads one Markdown entry at a time. The broker also supports snapshot-pinned bundle
resources as described in [Skill Bundle Delivery Proposal](skill-bundles.md). Client activation and cross-client
acceptance remain separate checks.

Start a skill at version `1`. Increase its positive integer `version` for every committed change to its instructions or
operational metadata, including `tools`, `agents`, `secrets`, or `companion`. Keep the stable skill ID across revisions.
Treat the version as a revision counter; it does not promise compatibility or follow semantic versioning. A
snapshot-pinned read identifies the exact source the agent selected, while the version tells a person which reviewed
revision they have.

The human reviewer checks the version change when accepting a revision; the current validator does not compare a
revision with Git history to enforce increments.

Agents may prepare or revise proposals, but only a human reviews and merges canonical vault changes. Before setting a
proposed skill to `active`, the human should run its documented checks against synthetic fixtures: fake accounts and
data, no real credentials, and no external or irreversible side effects. Keep the expected outcomes with the skill's
review evidence and rerun the checks after each version change. These checks establish only the exercised fixture path;
they do not establish live provider access, agent authorization, or safe behavior in every environment. The current
selector and broker do not execute skills or provide this test harness.

## Proposed Requirements For A Future Runtime

Before a runtime supplies secrets to a skill, its owner must choose and document the provider interface, identity
mapping, and value lifetime. Any implementation must meet these requirements:

- Resolve only identifiers declared by the selected skill, using a secret store configured outside the vault.
- Authorize access for the invoking agent and task. A skill's metadata alone must not grant access.
- Fail before a side-effecting step when an identifier is missing or access is denied. Errors must identify the
  missing identifier without exposing a value.
- Make each value available only to the operation that needs it and for the shortest practical duration. Do not put
  values in prompts, vault entries, task checkpoints, session transcripts, logs, diagnostics, or generated output.
- Keep proposed or draft skills from receiving credentials. Human review and activation remain required before a
  skill becomes available for use.

The runtime must be tested with synthetic identifiers and values. Tests should establish that retrieval returns only
the skill source, unauthorized and undeclared identifiers are denied, missing values fail before side effects, and
values do not appear in captured prompts, logs, errors, or outputs. Such tests cover the implemented path only; they
do not prove that every provider, tool, or agent is incapable of exposing a value.

## Ownership And Status

The secret-store and runtime owners must select the provider interface and identity policy before implementing
injection. The current broker remains retrieval-only. On 2026-12-06 the owner accepted the design below as the
Phase 5 baseline, with authority and deployment choices deferred to implementation. It is not an implemented access
boundary.

## Proposed Identity And Access Design

An agent identity identifies an authenticated client or workload, not a model name, a skill's `agents` field, or a
caller-supplied label. A trusted owner-managed authority would bind credentials to identities and maintain grants
outside the vault. The broker must authenticate the connection before accepting requests and derive the identity from
that connection. Missing, invalid, expired, or revoked credentials must fail closed. Credential provisioning,
rotation, revocation, transport, and the authority's storage are decisions for the owner before implementation.

For each visibility level, a grant would select one of these capabilities. No grant means no access to that level;
grants are explicit rather than inherited from another level.

| Capability | Proposed authority |
| --- | --- |
| Read-only | Search and read authorized entries. |
| Propose-only | Read authorized entries and submit proposed changes for human review. |
| Trusted | Read and submit proposals with any additional operational privileges separately granted by the owner. This does not authorize merging vault changes. |

All agent changes remain proposals; a human reviews and merges them. The owner must define any additional trusted
operations explicitly before implementing them. A grant to read a skill does not grant access to its companion, a
secret, an external tool, or a task. The skill's `agents` metadata can further restrict eligibility, but cannot grant
authority. A public companion reference must itself contain no sensitive information; an unauthorized request for the
companion must reveal neither its content nor private metadata. A project slug supplied for rule selection is scope
context, not proof of identity or authorization.

Authorization must cover every route to data, including search, ordinary and exact reads, selectors, errors, indexes,
mirrors, cached results, and refreshes. Filtering only a selector is insufficient. The enforcement point must prevent
direct access to backing files and state by less-privileged clients; a process running as the vault owner is not
isolated from that owner's files by a broker policy alone. Existing full-vault connections require migration or
isolation before treating any client as public-only. Revocation must apply to subsequent requests, including existing
sessions, and refresh must not widen a session's access.

Before deployment, the implementation owner must test each capability at each visibility level with synthetic entries
and distinct identities. Tests must exercise all retrieval routes, direct backing-store access, denied and malformed
credentials, revocation during a session, refresh, and attempts to read a private companion through a public skill.
They must also verify that proposals cannot write or merge the checked-out vault, and that denied responses and logs do
not reveal private content. These tests establish only the implemented deployment boundary.

The owner must choose the identity authority, credential lifecycle, trusted operations, and deployment isolation model
before implementation. Phases 8–12 own implementation; until then, connect only clients authorized for the current
full-vault owner boundary. See the [roadmap](../ROADMAP.md#phase-5-rules-and-skills-core).
