---
id: decision-python-to-rust-interim-phase
type: decision
title: "Python to Rust: Interim Phase"
created: 2026-12-15
modified: 2026-12-15
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [documentation]
---

# Python to Rust: Interim Phase

## Purpose

This document describes the interim phase between the current Python-heavy build and test machinery and the
target state where every project-owned check, helper, and test fixture is Rust. It exists so that agents and
contributors know what to do when they meet the remaining Python while the migration is in flight, rather than
treating the old scripts as supported tools.

The target state is not yet reached. `tests/` and `build/` still contain Python files that were written before
the Rust-first ethos was adopted in `AGENTS.md`. Those files are legacy to be ported; some remain active runtime
dependencies until their callers are migrated.

## The ethos

- This is a Rust project. New automation is Rust-driven: use the `xtask` crate,
  `build.rs`, a `[[bin]]` or example target, or tests. The `xtask` crate and any other tooling crate follow the
  same Rust rules as the rest of the workspace.
- Existing POSIX `build/*.sh` runners stay as thin launchers; do not add logic to them. Logic belongs in Rust.
- Third-party Python the project deploys as-is (NoteDiscovery and `NOTEDISCOVERY_PYTHON`) is not ours to port.
  Everything else under `build/` and `tests/` is project code and is in scope for the migration.
- If an existing file, document, or CI step references a project Python script, treat that as a defect to port
  to Rust, not a tool to run. If a Rust replacement for a required check does not exist yet, report that the
  check could not run and propose or implement the port; do not fall back to Python.

## What the interim phase means in practice

During the interim phase you must not:

- write, add, run, or depend on Python for the project's own code, including one-off helper scripts, data
  munging, and throwaway checks;
- treat a `build/*.py` or `tests/*.py` file as an approved way to run a check. A check that only exists in
  Python has not been run. Say so, then port it or propose the port;
- hide a Python or shell invocation behind a new Rust command (for example, an `xtask` binary that merely
  execs `python3` on the old script). That is a temporary transition wrapper, not a migration, and does not
  satisfy the target;
- add logic to a `build/*.sh` launcher. Launchers forward to Rust; they do not implement behaviour.

During the interim phase you must:

- port behaviour to Rust and keep the original Python only until the Rust replacement has equivalent
  evidence (same inputs, same failure assertions, same opt-in boundaries);
- report checks that could not run because no Rust replacement exists, rather than running the Python
  original to fill the gap;
- inventory each Python file you touch: owner, callers, inputs, outputs, platform assumptions, security
  properties, replacement, tests, and disposition. Filenames alone miss embedded strings, `Command`
  invocations, build scripts, CI, and Nix expressions, so search those too;
- keep synthetic fixtures isolated and clean up only resources the test owns.

## Current inventory

At the time of writing, `git ls-files` finds Python files in two trees. Counts include runtime helpers,
developer utilities, checkers, fixtures, and historical probes; they are not a list of files to delete blindly.

### `build/` (16 files)

These are the project's own build and runtime helpers. Several are invoked by the controller or broker at
runtime, so replacing them touches product code, not just developer tooling.

| File | Role | Status |
|---|---|---|
| `check-error-exports.py` | rustdoc JSON checker for the crate error-module shape | Removed; Rust binary `check-error-exports` |
| `check-rules-budget.py` | token/byte budget for always-on rules | Removed; Rust binary `check-rules-budget` |
| `check-rust-api.py` | public API shape checker | Removed; Rust binary `check-rust-api` |
| `check-rust-entry-points.py` | entry-point shape checker | Removed; Rust binary `check-rust-entry-points` |
| `check-rust-public-prelude.py` | public prelude checker | Removed; Rust binary `check-rust-public-prelude` |
| `check-skill-companion-bodies.py` | companion disclosure / excerpt check | Port to `cargo xtask` |
| `prompt-cache-probe.py` | prompt-cache probe | Port or retire after equivalent Rust coverage |
| `prepare-public-generation.py` | public generation preparation at runtime | Part of the public-generation runtime family; trace callers before porting |
| `public-mirror-content-contract.py` | mirror content contract | Part of the public-generation runtime family |
| `public-session-helper.py` | public session helper at runtime | Large runtime helper; trace callers and security properties first |
| `public-session-prepare.py` | public session preparation at runtime | Trace callers first |
| `public-session-supervisor.py` | public session supervisor at runtime | Trace callers first |
| `select-rules.py` | rule selection used by the broker | Port to the shared selector library (decision pending) |
| `select-skills.py` | skill selection used by the broker | Port to the shared selector library (decision pending) |
| `validate-skill-bundles.py` | skill bundle path validation | Retained for selector and public-generation runtime callers until their migration |
| `verify-public-archive.py` | public archive verification | Port; must preserve the archive ancestry and mount-boundary checks |

The existing `build/*.sh` runners (for example `build/check.sh`, `build/test.sh`,
`build/vault-commit.sh`) still contain legacy logic. The intended end state is
thin launchers with that logic moved into Rust. Do not add new logic to the shell runners.

`build/check.sh` currently runs Cargo, the Python rustdoc driver, Nix formatting, vault validation, and the
rule-budget check. `build/test.sh` discovers the shell suites. Both need Rust-owned entry points and
implementations; a Rust wrapper around the old scripts is only a temporary transition.

### `tests/` (43 files)

These are test fixtures, regression suites, and opt-in probes. They include reusable fixture machinery,
topology and namespace probes, MCP relay tests, public-session tests, Phase 5 client and skill trials, and
the owner-broker live probe.

Port the behaviour and failure assertions, including opt-in boundaries, rather than merely changing file
extensions. Rust tests also embed Python or shell fixtures and launch external interpreters; port those too.

Historical trial records may remain as documentation, but executable test coverage must have a Rust
replacement or a recorded, owner-approved disposition. Do not mark a phase complete merely because a tool
has been ported.

## Port sequence

Follow the sequence in [rust-cross-platform-migration-handoff.md](rust-cross-platform-migration-handoff.md).
In brief:

1. Baseline and dependency map: record the exact commit, current files and invocations, capabilities,
   platform assumptions, and test exclusions. Run safe synthetic baselines where available.
2. Migrate by behavioural boundary. Preserve existing safeguards and tests until their Rust replacements have
   equivalent evidence. Do not hide Python or shell invocations behind a Rust command and call it Rust-only.
3. Keep Nix as an optional adapter, not an implicit prerequisite for ordinary Cargo use.
4. Report failed, skipped, and unavailable checks. Do not weaken a security property to make a platform
   build pass.

The linked handoff is historical: its branch, checkpoint, and push instructions may be stale. Current user
instructions and `AGENTS.md` take precedence. Pushing is authorized as part of the agent's git management (owner's
standing instruction, 2026-12-19).

## Baseline and parity evidence

At commit `761d685`, the user reported a `.test` run in the pinned Nix environment in which every suite passed
except `tests/public-mirror-content-contract.sh`. Its sample-vault assertion expected 27 files and observed 29;
the other 17 tests in that suite passed. This is user-reported evidence, not a run performed under this plan.
The run took about 105 seconds. Earlier archive failures under `/tmp` stopped when the user selected `/var/tmp`;
the current shell test runner defaults its test `TMPDIR` to `/var/tmp`, accepts `SOT_TEST_TMPDIR`, announces each
suite, and exits on interruption. These are current Linux behavior, not a cross-platform guarantee.

Do not run the legacy Python to create a new comparison baseline. Instead, read its source and tests as published
specifications; inventory their inputs, outputs, limits, failure cases and callers. Translate each existing
synthetic case into a Rust test with explicit expected results, including rejection and boundary cases. Use
existing recorded results, such as the user-reported run above, as historical evidence only. Record case-by-case
coverage and any ambiguity or behavior that cannot be independently established. A passing Rust suite does not
prove full parity with unexecuted Python or a real Basic Memory integration. Leave the legacy implementation and
its callers in place until equivalent evidence and the required caller updates exist; report the remaining gap.

## First implementation slice: public mirror content contract

Start with this bounded slice, not the whole Python migration:

1. Inspect the current worktree and `AGENTS.md`, load the applicable Rust rules, and preserve unrelated changes.
   Read `documentation/public-mirror-content-contract.md`, `build/public-mirror-content-contract.py`,
   `tests/public-mirror-content-contract.py`, and `tests/public-mirror-content-contract.sh` without executing
   them. Search for all callers and package dependencies. In particular, `build/verify-public-archive.py`
   imports the contract at runtime; replacing only the test does not migrate that runtime.
2. Record a compact inventory for these files: purpose, callers, inputs, outputs, limits, failure behavior,
   platform assumptions, security properties, proposed replacement, tests, and disposition. Update it as
   discoveries are made. Use synthetic data and the checked-in sample vault only.
3. Implement a Rust contract and tests using an appropriate existing workspace target. Keep the scope focused;
   do not introduce a library crate solely to avoid using an existing suitable target. Preserve typed YAML
   behavior, duplicate-key and unsupported-form rejection, byte/node/depth limits, body and separator rules,
   permalink grammar and collision checks, templates, and project binding. Treat the existing tests and
   contract document as the detailed checklist; preserve all meaningful success and failure cases, not just
   the sample-vault assertion. Review parser behavior explicitly rather than assuming a new YAML library matches.
4. Replace the fixed file-count assertion with a meaningful sample-vault invariant: enumerate and audit every
   applicable entry and verify expected classifications and errors. Do not assume that a larger count alone
   establishes compatibility, and do not update 27 to 29 as the only fix.
5. Run focused Rust tests, the affected build, the pinned formatter and Clippy; report commands and outcomes.
   Review coverage against every old case and document any unverified parity. Run the new Rust path without
   Python and do not run `.test` or a shell suite that invokes project Python. Follow all new-library checks
   from `AGENTS.md` if a library crate is actually introduced.
6. Define the test and runtime cutover separately. The test runner may point to a Rust suite only after the
   corresponding coverage is demonstrated. The verifier still imports the Python implementation, so retain
   that file and explicitly report that public archive runtime migration is unfinished until its caller is
   ported and verified. Do not wrap the legacy Python in Rust or claim the full `.test` suite passes.

Commit only your own changes in a reviewable migration step. Push per the version-control rule; the agent owns git
management. If a required behavior cannot be
established from the specification and recorded evidence, preserve the old path and report the specific gap;
do not weaken validation or invent an owner decision.

### Inventory and disposition for this slice

| File | Callers, inputs, outputs | Replacement and disposition |
|---|---|---|
| `build/public-mirror-content-contract.py` | Imported at runtime by `build/verify-public-archive.py`; strict YAML/event limits, typed values, body and separator rules, permalink grammar and collisions | Retained unchanged for the runtime. The Rust binary reimplements the contract for tests; runtime cutover waits for the verifier port, and parity with the unexecuted Python is not independently established |
| `tests/public-mirror-content-contract.py` | Synthetic success/failure cases plus the fixed sample-vault count | Specification only, not executed. Its cases are ported to Rust unit tests, and the fixed count is replaced by an enumerated invariant: every entry is parsed and classified, only the six placeholder templates under `_templates/` fail plain parsing, and no path is unsupported |
| `tests/public-mirror-content-contract.sh` | Shell suite entry point | Repointed to `cargo test` for the Rust binary and its CLI integration tests |

Parser note: the Rust port reads frontmatter through the `saphyr-parser` event stream. Plain date and timestamp
scalars resolve to typed values, while quoted dates remain strings. Anchors, aliases, tags, explicit documents,
merge keys, duplicate and non-string keys, comments, and the byte, node, and depth limits all fail closed. A
plain integer with more than 4,096 digits also fails closed to bound radix conversion work; this is a stricter
limit than the legacy contract for some integer forms. Underscores and radix prefixes do not count as digits. A
column-zero `...` line is rejected before parsing because the event stream cannot distinguish an explicit document
end from an implicit one; block-scalar content is indented, so it is unaffected. No Python was run for this slice.

## The selector library decision

`build/select-rules.py` and `build/select-skills.py` (and their `tests/` counterparts) are the largest
selector surface. Whether they become one shared selector library, stay as two `xtask` binaries, or split
between the controller and `xtask` is an owner decision that is still open. Do not invent it. Non-dependent
work proceeds; name the decision explicitly when it blocks completion.

A Rust `select-skills` binary already exists under `xtask` (`xtask/src/bin/select_skills.rs`). Its
relationship to `build/select-skills.py` and to any future shared library needs an owner decision before the
Python original is retired.

## Verification during the interim phase

Before reporting code complete, run the applicable build, behaviour tests, formatter, and Clippy in the
declared environment. Confirm the intended formatter configuration applies, including in a throwaway crate.
Report any check that could not run or failed.

A checker that has no Rust implementation yet counts as unable to run. Report it; do not substitute the
Python original. The same applies to Python test suites: if a `tests/*.py` suite has no Rust replacement,
its absence is a known gap, not a pass. Record it in the work tracker with its disposition (port, retire with
owner approval, or keep as documentation-only history).

For a new Rust library crate, generate rustdoc JSON with private items using the pinned toolchain and run
`cargo run -p sot-xtask --bin check-error-exports --`, `cargo run -p sot-xtask --bin check-rust-public-prelude --`,
and `cargo run -p sot-xtask --bin check-rust-entry-points --` against it, passing the rustdoc JSON path after `--`.

## Third-party Python (not ours to port)

- NoteDiscovery, launched through Python by `controller/engine/src/notes/server.rs`.
- Basic Memory, resolved by `controller/engine/src/vault/service.rs`.
- The `NOTEDISCOVERY_PYTHON` variable and any pinned third-party interpreter the project deploys as-is.

These integrations currently affect normal functionality. The target is a Python-free default or a
replacement with equivalent user-facing behaviour; optional integrations may require their own explicitly
installed dependencies, but the base app must run without them. Do not claim parity from a mock. This is a
target, not a claim that the current app already meets it.

## Bundle validator port: state and handoff

**Complete (Phase 2c):** the validator runs in-process as `content::bundles` (walk, scan, three CLI modes),
`content::validate` and the engine's manifest family call it directly, and `xtask validate-skill-bundles` is a thin
CLI wrapper. `content/tests/bundle_golden.rs` compares the Rust CLI against `build/validate-skill-bundles.py` byte
for byte (the usage line swaps `.py` for the bin name); the Python file survives only as Phase-3 public-session
payload. Historical faults fixed during the port: the pattern table's `skill-name-x` case, the missing positive-digit
dispatch in the JSON parser, the RFC 3339 fractional-second offset slice, year-0000 rejection, and the path
category policy (Python allows Zs spaces; the Cf table is the Unicode 15.1 set). Documented divergence: Python's
`json` decodes lone-surrogate escapes, which fail later at `.encode("utf-8")`; the port rejects them at parse time.

- **In the build and green:** `xtask/src/bin/validate_skill_bundles.rs` (still exits 2 by design) with
  `error.rs` (typed errors) and `frontmatter.rs` (restricted frontmatter dialect, CR/LF/CRLF, byte limits).
  `cargo test -p sot-xtask --bin validate-skill-bundles --locked` passes 5 tests.
- **Unregistered work in progress (not compiled, tests failing):** `json.rs`, `url.rs`, `patterns.rs`, `path.rs`
  in the same directory cover metadata validation with duplicate-key rejection, URL and RFC 3339 checks,
  full-match regexes, and percent-decoded path safety. Known faults to fix before registering them:
  the pattern table wrongly expects `skill-name-x` to be invalid (it is a valid skill ID), the JSON parser
  rejects a valid document, and an RFC 3339 stamp with a fractional second plus offset fails.
- **Still to do:** descriptor-relative walk behind a filesystem trait (`rustix` openat with `O_NONBLOCK`),
  scan orchestration, CLI modes and golden output, then the caller cutover. The build checklist is
  Reviewer's spec for `validate-skill-bundles.py` (case IDs A-G).
- **Decisions taken so far:** hand-rolled URL and calendar checks instead of the `url` crate (Python's
  acceptance set differs); duplicate JSON keys rejected at every depth; `NaN`/`Infinity` and big integers
  kept because Python's `json` accepts them; Unix-only descriptor policy; legacy mode keeps exit 0 on
  failure for now, documented with a comment.

## Related documents

- [AGENTS.md](../AGENTS.md) — the standing Rust-first and scripting rules.
- [Rust and Cross-Platform Migration Handoff](rust-cross-platform-migration-handoff.md) — the full migration
  sequence, inventory method, and platform analysis.
- [ROADMAP.md](../ROADMAP.md) — phase status; a phase box is not checked until its rules are met, and a
  checked box names its evidence.
- [Phase 5 Work Tracking](phase5-work.md) — current work sequence and partial evidence.
