---
id: procedure-rust-cross-platform-migration-handoff
type: procedure
title: Rust And Cross-Platform Migration Handoff
created: 2026-12-15
modified: 2026-12-15
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [documentation]
---

# Rust And Cross-Platform Migration Handoff

## Objective And Current State

The owner wants every project build and test implemented and driven in Rust. Project shell launchers are not required:
provide Cargo or Rust executable entry points directly. A supported installation of the app must not require Nix,
Python, a shell, or a Rust toolchain at runtime. Nix may remain an optional development and packaging integration.
Native Windows and macOS are targets alongside Linux; WSL is a Linux environment, not evidence of native Windows
support. This is a migration objective, not a claim that the current app already meets it.

Start by checking the branch, upstream and worktree. The handoff was written on 2026-12-10 from clean checkpoint
`a8f1186` on `codex/phase5-unfinished-checkpoint`. The owner normally wants reviewed, atomic commits pushed to this
branch. Preserve unrelated work and verify the remote before publishing. The earlier
[Phase 5 handoff](phase5-handoff-2026-12-10.md), [work tracker](phase5-work.md), and [roadmap](../ROADMAP.md) retain the
evidence and remaining acceptance gates. Do not mark Phase 5 complete merely because a tool has been ported.

Standing exclusions remain in force: use the sample vault and synthetic fixtures only; do not access personal vault
data or TheOracle, and do not test or reinstall Hermes. Controller suite runs must exclude the complete
`vault::connect::tests::` module **and** Hermes-named tests. Preserve the owner's approved skill text and lifecycle;
skill revisions need the documented review, not just a successful model trial. The owner accepted review plus
documented detection limits for public references; see [Entry Schema](schema.md#owner-review-of-public-references).

## Rules And Working Method

Before code changes, follow [AGENTS.md](../AGENTS.md): use the Source of Truth broker to find and read applicable
language rules, inspect frontmatter, and read the Rust core first. Use the checkout's sample rules only if the broker
is unavailable or lacks the needed entry; do not change the selected vault or index. The fixture broker observed in
the prior session returned project `sot-fixtures`; verify the boundary before using it. Do not infer project identity
from a path. The project-specific macro rule applies only when the trusted `source-of-truth` project scope and macro
work both apply. Read the relevant repository skills and rules before editing Rust or Nix.

Inventory and migrate by behavioral boundary. Preserve existing safeguards and tests until their Rust replacements
have equivalent evidence; do not hide Python or shell invocations behind a Rust command and call that Rust-only.
Historical trial records may remain as documentation, but executable test coverage must have a Rust replacement or a
recorded, owner-approved disposition. Keep synthetic fixtures isolated and clean up only resources the test owns.
Report failed, skipped and unavailable checks, and do not weaken a security property to make a platform build pass.

## Inventory To Verify

At `a8f1186`, `git ls-files` found 16 Python and 25 shell files under `build/`, plus 43 Python and 21 shell files
under `tests/`. Counts include runtime helpers, developer utilities, fixtures and historical probes: they are not a
list of 105 files to delete blindly. First produce a tracked, file-by-file inventory with owners, callers, inputs,
outputs, platform assumptions, security properties, replacement, tests and disposition. Also search generated scripts,
embedded Python/shell strings, `Command` invocations, build scripts, CI, Nix expressions, documentation and packaged
artifacts; filenames alone miss dependencies. Inspect current state rather than treating these counts as immutable.

Known starting points:

- `build/check.sh` runs Cargo, the Python rustdoc driver, Nix formatting, vault validation and the rule-budget check.
  `build/test.sh` discovers shell suites. Both need Rust-owned entry points and implementations; a Rust wrapper around
  the old scripts is only a temporary transition and does not satisfy the target.
- The `check-rust-api`, `check-rules-budget`, and related xtask binaries implement rule enforcement.
  The published Rust rules currently name some Python checkers; coordinate a published-rule update with the owner
  when replacements are ready. Do not quietly remove an authoritative check or claim an unapproved rule change.
- `content::validate` (behind `cargo run -p xtask --bin validate-vault`), `build/validate-skill-bundles.py` and
  `build/check-skill-companion-bodies.py` enforce vault schema, bounded bundle paths and companion disclosure
  checks. Their synthetic suites define important edge
  cases, including owner-review diagnostics that must not print private content.
- `build/select-rules.py`, `build/select-skills.py`, `build/verify-public-archive.py`,
  `build/prepare-public-generation.py`, `build/public-mirror-content-contract.py` and the
  `build/public-session-{prepare,helper,supervisor}.py` family are more than test utilities. Controller and broker code
  invokes several at runtime. The broker also generates a Python stdio launcher in
  `controller/engine/src/vault/broker.rs`. Trace all callers and packaging before replacing them.
- `tests/` contains Python and shell regression suites, reusable fixture machinery, and opt-in host/client/model
  probes. Rust tests also embed Python or shell fixtures and launch external interpreters. Port the behaviors and
  failure assertions, including opt-in boundaries, rather than merely changing file extensions.
- `controller/engine/src/notes/server.rs` starts NoteDiscovery through Python and
  `controller/engine/src/vault/service.rs` resolves Basic Memory. These third-party integrations currently affect normal
  functionality. Decide and implement a Python-free default or replacement with equivalent user-facing behavior;
  optional integrations may require their own explicitly installed dependencies, but the base app must run without them.
  Do not claim parity from a mock.
- `flake.nix` and Nix helpers define optional environments, packages and checks; some invoke Python probes or assume a
  Nix store. `configuration/src/toolchain.rs`, `PRJ_ROOT`/`PRJ_CACHE` setup and current developer shortcuts also need
  review for non-Nix operation. Keep Nix as an optional adapter, not an implicit prerequisite for ordinary Cargo use.
- Linux-specific Unix sockets, `rustix`/`openat2`, file ownership, process groups, Bubblewrap, `/proc`, systemd and
  desktop launch paths require explicit platform analysis. Existing conditional compilation is not proof of working
  Windows or macOS behavior. Public-broker isolation and same-user/host-secret isolation have documented limits.

## Migration Sequence

1. **Baseline and dependency map.** Record the exact commit, current files and invocations, current app and tool
   capabilities, supported platform assumptions, and test exclusions. Run safe synthetic baselines where available;
   record pre-existing failures without presenting them as new regressions. Trace which features need Git or other
   executables and decide whether to bundle, replace or make each dependency optional. Confirm the product behavior
   and feature boundaries before removing Basic Memory or NoteDiscovery.
2. **Rust tooling foundation.** Design a focused Cargo workspace tooling target with a small entry point and the
   published prelude/error conventions. Provide native commands for build, test, formatting and checks, preserving
   exit status, diagnostics, working directory, failure ordering and fixture isolation. Cargo and the required Rust
   toolchain are development prerequisites; they are not installed-app runtime prerequisites. If a new library crate
   is created, run all new-crate checks and API-path tests required by AGENTS.md. Bootstrap checks must remain usable
   while the existing Python checkers are being replaced; record the temporary dependency explicitly.
3. **Port checks and validators.** Move rustdoc API checks, rule budgets, schema/companion and bundle validation into
   Rust. Compare old and new results against the same synthetic success, failure, malformed and boundary fixtures,
   including diagnostics and exit codes. Preserve normalized-byte thresholds, size and time limits, private-data
   redaction, safe paths and owner-review semantics. Retire each old executable only after parity and caller updates.
4. **Port test suites and fixtures.** Replace shell and Python tests with Cargo-driven Rust integration/unit tests,
   grouped by behavior with shared test preludes and owned temporary resources. Port security, failure-injection,
   broker/client and native activation tests, including process cleanup and timeout checks. Distinguish pure tests from
   explicitly opt-in host/client trials; retain actual-client evidence and exclusions. Embedded interpreter fixtures
   count as dependencies and need Rust fixtures or a documented, explicitly optional external integration.
5. **Replace project runtime helpers.** Port selection, archive preparation/verification, mirror integrity,
   materialization and session orchestration into Rust with equivalent snapshot binding and fail-closed behavior.
   Replace the generated Python launcher with a Rust executable/protocol adapter. Use capability-based paths,
   bounded input and output, typed errors with sources, explicit lifecycle and teardown, and tests for stale snapshots,
   symlinks, traversal, resource limits, cancellation, cleanup and data isolation. Keep the public and owner
   boundaries distinct. Do not broaden per-agent authorization or claim host-secret isolation.
6. **Remove required Python services.** Establish and implement the Python-free default for note browsing, vault
   search and agent access, preserving existing data formats, user workflows and local access controls. A bundled
   executable or optional external adapter may be appropriate only if it meets the no-required-Python constraint and
   is independently verified. Document feature differences and migration; do not assume replacing an executable
   preserves indexing, search semantics, protocol compatibility or public/private boundaries.
7. **Native platform adapters and distribution.** Separate portable behavior from Linux-specific containment,
   socket, filesystem, credential and process lifecycle adapters. Design and test native Windows and macOS
   equivalents or explicitly block unsupported sensitive features until an equivalent boundary exists. Define
   installation, executable discovery, paths, permissions, atomic publication, process shutdown and updates for each
   platform. Update Cargo, optional Nix packaging, CI and user documentation after the implementations work.
8. **Retire and verify.** Remove superseded scripts and required interpreter/Nix references, preserving historical
   evidence in prose. Search tracked source, generated output and packaged artifacts for hidden dependencies. Run the
   complete supported matrix and document known optional integrations. Review the final diff and push atomic
   checkpoints; leave the tree clean except for independently owned work.

## Acceptance Criteria

- A clean supported developer machine with Rust/Cargo and explicitly documented native build prerequisites can build,
  format, lint and run the project test suite without Nix, Python or a shell interpreter. Tests are Rust-driven in
  implementation as well as orchestration. Required feature tests are not silently skipped.
- A packaged installation runs its supported default app, note browsing, vault search and agent-facing workflows
  without Nix, Python, Cargo, a shell, or Nix store paths. Test this on clean machines with those executables absent
  from `PATH` and unavailable through inherited configuration. Record exactly which integrations are optional and
  what the base app supports; verify actual user-facing behavior, not only process startup.
- Native Linux, Windows and macOS builds and relevant tests run on each OS. A WSL run is separate Linux evidence.
  Verify platform-specific security and lifecycle boundaries independently; a Linux Bubblewrap trial cannot establish
  Windows or macOS containment. Any unsupported feature is explicitly unavailable with an actionable error, not
  silently downgraded. Full cross-platform claims require native acceptance on all intended systems.
- Replacement checks retain the meaningful existing success and failure contracts, limits, source errors and
  privacy protections. Compare old and new synthetic fixtures during transition and independently review deviations.
  Preserve the owner's review requirement for disclosures and do not print private contents in diagnostics.
- The Rust workspace builds and passes appropriate tests, the pinned formatter and Clippy in the declared environment;
  verify non-Nix execution separately. Run the complete applicable AGENTS.md checks, including rustdoc, API checkers,
  source-error review and missing-docs checks for any new library crate. Report baseline failures and host
  prerequisites.
- Phase 5 remains governed by its own roadmap gates. Current partial Pi/model evidence, unverified client refresh,
  shell-skill behavior failures, identity/isolation limits, and the explicit Hermes exclusion remain visible until
  separately resolved or the owner directs a change to acceptance.

## First Action In The Next Window

The next agent should inspect Git state, this handoff, the Phase 5 tracker, AGENTS.md and the actual build/test/runtime
call graph. Produce the dependency inventory and a reviewed first implementation slice; use the owner's Rust-only and
cross-platform direction above. Publish reviewed checkpoints to the existing branch and keep a durable continuation
record. Do not consume the remaining window by starting an incomplete all-at-once conversion.
