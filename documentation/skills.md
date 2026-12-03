# Skill Secret Handoff

This document records the current broker behavior and the requirements for a future skill runtime. It does not define
a provider integration or claim that secret delivery is implemented. The proposed requirements below need owner review
before implementation.

## Current Behavior

A skill's `secrets` frontmatter field names environment variables or secret-store keys. It must not contain values.
The vault validator checks supported metadata shapes and some known credential patterns, but it cannot detect every
secret or determine whether an arbitrary string is a secret value. Keep secret values out of skill files, Git history,
fixtures, and generated documentation.

The current broker lists active public skill summaries with `sot_skills_select` and returns the exact source of a
selected skill through snapshot-pinned `bm_read`. It does not resolve secret identifiers, connect to a secret store,
or inject values into an agent or tool. A skill listing or read therefore grants no secret access. The broker runs
under the owning user's identity; these tools do not provide per-agent secret authorization.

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
injection. The current broker remains retrieval-only. Per-agent visibility and secret authorization belong to the
later identity and access design; see the [roadmap](../ROADMAP.md#phase-5-rules-and-skills-core).
