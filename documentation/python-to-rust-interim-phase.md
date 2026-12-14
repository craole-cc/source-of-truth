# Python to Rust: Interim Phase

## Purpose

This document describes the interim phase between the current Python-heavy build and test machinery and the
target state where every project-owned check, helper, and test fixture is Rust. It exists so that agents and
contributors know what to do when they meet the remaining Python while the migration is in flight, rather than
treating the old scripts as supported tools.

The target state is not yet reached. `tests/` and `build/` still contain Python files that were written before
the Rust-first ethos was adopted in `AGENTS.md`. Those files are legacy to be ported, not active project code.

## The ethos

- This is a Rust project. New automation is Rust-driven: use the `xtask` crate (`cargo xtask <command>`),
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
| `check-error-exports.py` | rustdoc JSON checker for the crate error-module shape | Port to `cargo xtask check-error-exports` |
| `check-rules-budget.py` | token/byte budget for always-on rules | Port to `cargo xtask` |
| `check-rust-api.py` | public API shape checker | Port to `cargo xtask` |
| `check-rust-entry-points.py` | entry-point shape checker | Port to `cargo xtask check-rust-entry-points` |
| `check-rust-public-prelude.py` | public prelude checker | Port to `cargo xtask check-rust-public-prelude` |
| `check-skill-companion-bodies.py` | companion disclosure / excerpt check | Port to `cargo xtask` |
| `prompt-cache-probe.py` | prompt-cache probe | Port or retire after equivalent Rust coverage |
| `prepare-public-generation.py` | public generation preparation at runtime | Part of the public-generation runtime family; trace callers before porting |
| `public-mirror-content-contract.py` | mirror content contract | Part of the public-generation runtime family |
| `public-session-helper.py` | public session helper at runtime | Large runtime helper; trace callers and security properties first |
| `public-session-prepare.py` | public session preparation at runtime | Trace callers first |
| `public-session-supervisor.py` | public session supervisor at runtime | Trace callers first |
| `select-rules.py` | rule selection used by the broker | Port to the shared selector library (decision pending) |
| `select-skills.py` | skill selection used by the broker | Port to the shared selector library (decision pending) |
| `validate-skill-bundles.py` | skill bundle path validation | Port to `cargo xtask` or the controller |
| `verify-public-archive.py` | public archive verification | Port; must preserve the archive ancestry and mount-boundary checks |

The corresponding `build/*.sh` runners (for example `build/check.sh`, `build/test.sh`,
`build/validate-vault.sh`, `build/vault-commit.sh`) are thin launchers. Their Python or shell bodies are
legacy; the launchers themselves stay, and the logic moves to Rust behind them.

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
`cargo xtask check-error-exports`, `cargo xtask check-rust-public-prelude`, and
`cargo xtask check-rust-entry-points` against it. Those commands are the intended Rust replacements for the
Python checkers in `build/`; until they exist, the checks are reported as unable to run, not run through
Python.

## Third-party Python (not ours to port)

- NoteDiscovery, launched through Python by `controller/src/notes/server.rs`.
- Basic Memory, resolved by `controller/src/vault/service.rs`.
- The `NOTEDISCOVERY_PYTHON` variable and any pinned third-party interpreter the project deploys as-is.

These integrations currently affect normal functionality. The target is a Python-free default or a
replacement with equivalent user-facing behaviour; optional integrations may require their own explicitly
installed dependencies, but the base app must run without them. Do not claim parity from a mock. This is a
target, not a claim that the current app already meets it.

## Related documents

- [AGENTS.md](../AGENTS.md) — the standing Rust-first and scripting rules.
- [Rust and Cross-Platform Migration Handoff](rust-cross-platform-migration-handoff.md) — the full migration
  sequence, inventory method, and platform analysis.
- [ROADMAP.md](../ROADMAP.md) — phase status; a phase box is not checked until its rules are met, and a
  checked box names its evidence.
- [Phase 5 Work Tracking](phase5-work.md) — current work sequence and partial evidence.
