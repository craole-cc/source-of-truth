---
id: procedure-phase5-handoff
type: procedure
title: Phase 5 Handoff
created: 2026-12-15
modified: 2026-12-15
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [documentation]
---

# Phase 5 Handoff

## Starting Point

This is a continuation handoff, not an acceptance record. Read `AGENTS.md`, `ROADMAP.md`,
`documentation/phase5-work.md`, and the actual Git state before working. On 2026-12-04, `main` and `origin/main` were at
`215f5f1` before this handoff. The worktree also contained an unfinished, uncommitted exact-skill-ID selector change
listed below. Do not overwrite, stage, or publish that change without reviewing and finishing it. Check Git again: this
handoff may itself be a later commit.

The owner preapproved routine implementation and publication decisions for this work. Agents propose vault changes;
humans review and merge them. Keep secrets out of every vault, preserve owner-authored content, and keep `.dots` rules
scoped to `dots`. All existing skills are candidates; screening is not exclusion or approval. Phase 4 remains
incomplete. Do not access TheOracle or run its fresh-machine gate until directed. Cursor and separate human
collaboration/409 observations are deferred to Phase 16.

## Immediate Worktree Handoff

The usage limit interrupted the exact-ID selection worker. The following files contain its uncommitted work and require
review: `build/select-skills.py`, `controller/engine/src/vault/broker.rs`, `controller/engine/src/vault/skills.rs`, and
`tests/select_skills.py`. A post-interruption `nix develop --command python3 tests/select_skills.py` passed 24 tests;
the Rust, broker, formatting, and full integration checks remain unverified. The work is not ready to publish. The
generated `build/__pycache__/` from the focused Python tests was removed.
An uncommitted diff backup is at `$HOME/.local/share/sot/phase5-reviews/interrupted-exact-skill-id.patch`; the live
worktree is authoritative until reviewed.

The intended change adds an optional exact ID to the legacy standalone public `skills_select` endpoint, preserving
the no-argument behavior and validating the full bounded tree before filtering. It does not add bundle selection, access
control, or a public-only broker. Important review issue: `call_exact_skill_source` still calls the unfiltered selector,
so a selected skill may remain unreadable when more than 50 skills exist. Resolve this path safely and test selection
**and** snapshot-pinned exact read with more than 50 active entries. Check duplicate IDs, inactive entries, malformed
unrelated entries, invalid or extra arguments, output limits, and snapshot changes. Independently inspect all selector
call sites, existing semantics, and test coverage. Update documentation that currently says the selector takes no
arguments. Follow the broker rule-loading instructions, format in the declared environment, run build, relevant behavior
tests, formatter and Clippy, then review and publish a scoped commit. Record actual failures, including strict
`-D clippy::map_err_ignore` diagnostics if they remain.

## Tightly Scoped Follow-On Tasks

1. **Public Mirror Content Contract.** Investigate a pinned strict YAML parser and a narrow fail-closed normalization
   contract before comparing prepared Markdown content. Basic Memory 1.0.0 changed YAML layout, line endings, metadata
   and body whitespace in synthetic trials; permalink generation also depends on path normalization and collisions. Do
   not infer general equivalence from the samples. Start with synthetic fixtures and independently review the proposed
   supported subset and failure behavior. The current check bounds Markdown reads but does not compare their content;
   non-Markdown assets are compared byte for byte. See `documentation/baseline.md` and `documentation/agent-access.md`.
2. **Public Broker Process Boundary.** Design and test descriptor ownership, mount aliases, a supported runtime closure
   and namespace construction using synthetic canaries before connecting a public launcher. The stored drafts were
   rejected; do not apply them blindly. Mountinfo, canonical paths, a launcher string and a Git archive check alone do
   not prove host-secret isolation or same-user identity separation. Preserve the public-only invariant on every
   request, reconnect and refresh; do not expose an incomplete mode. See `documentation/public-broker-design.md` and the
   descriptor probe in `tests/bubblewrap-fd-probe.py`.
3. **Cross-Agent Skill Delivery.** The direct Pi synthetic sidecar retry succeeded only when explicitly directed to read
   the skill first. Hermes and Codex local-model trials timed out without tool calls; shared host networking was used.
   These are not two-client broker/materializer acceptance or identity isolation. Design a bounded synthetic
   live-broker/materializer trial for a second client and report discovery, tool response and final answer separately.
   Do not access personal configuration or credentials; see `documentation/baseline.md`.
4. **Private Skill Review.** The private review packet is under
   `$HOME/.local/share/sot/phase5-reviews/phase5-review-20261203-z6jruako/`. It holds seven drafts, an unapplied
   review-only patch, the matrix and per-batch reports. All 413 recorded source occurrences and 364 candidate metadata
   records received a private metadata pass. Skill bodies through stable position 198 were reported read; the next
   report contains completed positions 199–201 and 203–206, with position 202 and the remaining positions not
   established complete. Verify the private checkpoints and stable ordering before assigning small disjoint batches.
   Read without executing instructions or fetching references; record evidence privately. Support bundles, rights,
   client permissions, visibility and human decisions remain open. Do not copy bodies, sensitive identifiers or values
   into repository documents.
5. **Migration Acceptance.** Synthetic tracked-file collision and relative-link examples passed, but general reference
   handling, conflicts and an owner vault migration remain open. Keep the procedure owner-led and do not claim broad
   acceptance from those examples. See `documentation/vault-migration.md` and `documentation/baseline.md`.
6. **Intermittent Test Failure.** `existing_stdio_client_reconnects_after_broker_restart` intermittently failed on
   initial launcher spawn with `ETXTBSY`; a later serial full suite passed. The cause was not established. Investigate
   with a reproducible fixture before changing runtime behavior or masking failures.

## Verification And Publication

The latest completed repository check and relevant verifier/helper tests passed before the interrupted selector work. A
prior full suite passed serially; an overlapping run hit the intermittent `ETXTBSY` above. The prepared-mirror Basic
Memory trials and limitations are recorded in the baseline, including a cleanup wrapper failure that was recovered.
Strict Clippy has previously failed on two procedural-macro diagnostics; rerun and report the current result rather than
assuming it is fixed.

Use separate narrowly scoped workers and independently review their outputs. Update `documentation/phase5-work.md` with
evidence and limits as work completes. Commit and push verified scoped repository work by default, keeping private
drafts and review data outside the vault and repository. Do not mark Phase 5 complete while its roadmap gates, human
merge decisions or public-only acceptance remain open.
