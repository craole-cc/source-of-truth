---
id: procedure-phase5-handoff-2026-12-10
type: procedure
title: "Phase 5 Handoff: 2026-12-10"
created: 2026-12-15
modified: 2026-12-15
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [documentation]
---

# Phase 5 Handoff: 2026-12-10

## Status

The owner's subsequent Rust-only build/test and cross-platform runtime direction is recorded in the
[Rust And Cross-Platform Migration Handoff](rust-cross-platform-migration-handoff.md). Read it before continuing.

Phase 5 remains open. Continue from the `codex/phase5-unfinished-checkpoint` branch and check its current Git state
before making changes. The roadmap remains the acceptance checklist; [Phase 5 Work Tracking](phase5-work.md) records
the evidence and limits. Use synthetic fixtures and the sample vault only. Do not access the personal vault or
TheOracle, or test or reinstall Hermes. Exclude the complete `vault::connect::tests::` module and Hermes-named tests
from controller suites; a name-only Hermes filter is insufficient.

The latest continuation added verified owner CLI materialization, a passing isolated Pi internal-bundle `/reload`
trial, the owner-approved public-reference review boundary, and several rule-enforcement fixes. See the work tracker
for scope and evidence. Strict controller `map_err_ignore` Clippy still reports 127 unique sites; the workspace API
checks have other findings. The public-bundle Pi sidecar trials remain failures, and other client and visibility
activation checks remain open. The standing Hermes exclusion prevents running Hermes adapter acceptance.
The web-shared and topcoat public-prelude checks now pass after contextual export changes; topcoat's error-export and
entry-point checks also pass. The latest shell-skill behavior retries failed and the approved skill is unchanged. The
working tree may contain a separate `ROADMAP.md` formatting change; inspect and preserve it before further edits.

## Progress

- The owner broker selects and reads active internal and private standalone skills and bundles with snapshot pins.
  Public policy rejects the owner routes. A disposable opt-in live probe exercises standalone and bundle reads over
  the real owner socket; it starts no Basic Memory process. This is the shared owner-user boundary, not per-agent
  authorization or host-secret isolation.
- The owner accepted the documented skill lifecycle on 2026-12-10. Pi 1.8 discovered a synthetic local skill and
  read its sidecar. Two trials using a broker-materialized bundle discovered and read `SKILL.md`, but did not read
  its sidecar. A later isolated Pi trial materialized a synthetic internal owner bundle during a session, confirmed
  `/reload`, and read both its root and sidecar. Other clients and visibility levels remain open.
- A local Ollama probe reported 303 cached tokens out of 304 on a repeated request containing the exact published
  Rust core. This is bounded evidence for one local model and runtime, not provider-independent or product-level
  cache evidence.
- The workspace rustdoc driver is wired into the project check. The CLI and procedural-macro targets passed the
  latest scan; five targets had findings needing review. Strict Clippy has existing controller warnings, and
  `-D clippy::map_err_ignore` is blocked by two existing procedural-macro diagnostics.

## Verification And Remaining Work

Before the owner-materializer slice, the serial controller suite passed 158 tests with three ignored and the excluded
connection/Hermes tests filtered out. Workspace build and vault validation passed at that point. The pinned formatter
passed after the slice. The opt-in owner broker probe passed for internal/private standalone and bundle reads. The
materialized Pi sidecar trials failed as described above.

The owner materializer now has an explicit internal/private CLI route. Synthetic protocol tests cover resource and
snapshot rejection and a CLI process round trip; the disposable live owner-broker probe also materializes internal and
private bundles through the CLI and verifies their bytes. The serial controller library suite and workspace build passed
after the initial change. See the work
tracker for checks and limits. `cargo rustc --lib -- -D missing_docs` previously reported 97 existing undocumented
items. Continue with live materialized bundle activation and refresh, rule enforcement findings, skill behavior,
validator review, and the other unchecked roadmap gates. Do not close Phase 5 by deferring or weakening its remaining
criteria without the owner's direction.
