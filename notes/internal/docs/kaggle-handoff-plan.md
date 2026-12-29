---
id: procedure-kaggle-handoff-plan
type: procedure
title: Kaggle Worker Handoff Plan
created: 2026-12-15
modified: 2026-12-15
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [documentation]
---

# Kaggle Worker Handoff Plan

## Status (2026-12-15)

- Local SOT on branch `docs/kaggle-pr2-plan`, cut from `origin/main` at `2a0b971` (clean, after the Kaggle docs merge
  and the structural refactor: `library/` -> `content/` (now `notes/`), `selectors/` -> `controller/selectors/`).
- Kaggle kernel: `https://www.kaggle.com/code/craole/source-of-truth` (`kernel-metadata.json` aligned to this id).
- PR 2 scope is expanded beyond Python: **all project-owned non-Rust scripting (Python + POSIX shell) -> Rust**.

## Decisions

- **Compute:** Kaggle **GPU T4 x2** (2× 16 GB, separate cards), not TPU. ~30 GPU hrs/week shared quota (resets Sat
  00:00 UTC), 12 hr max session. No real pause: stop the session to save quota. Non-model tasks set
  `USE_GPU_MODEL = False` in the notebook so the model cells are skipped entirely.
- **Selector architecture (Decision A):** one shared Rust selector library for rules + skills, used by controller and
  xtask. No duplicated selector logic (no drift). The library is `controller/selectors/` (`sot-selectors`); the xtask
  `select-skills` binary is the starting point to fold in, not a parallel implementation to keep.
- **Boundaries:** `notes/` is public demo/seed content. Never put real secrets/tokens in repo, prompts, logs, or
  commits. GitHub token only via Kaggle Secret when push-from-Kaggle is used.

## PR 2 architecture rules (non-negotiable)

- **App-first heavy lifting:** domain logic (vault selection, rules/skills evaluation, config resolution, validation,
  seeding) belongs in core library crates (`sot-selectors`, `sot-engine`, `sot-configuration`), not duplicated
  inside `xtask`.
- **Thin `xtask` surface:** `xtask` is only a thin CLI/build/CI/verification orchestrator that calls core crates, or
  does workspace-level tasks the app binary itself cannot do.
- **Zero hidden wrappers:** no Python or shell invoked behind Rust commands; no business logic in `.sh` launchers. Thin
  `.sh` shims exist only temporarily while an external entrypoint (Nix/CI) requires them, and are deleted once callers
  use `cargo xtask` directly.
- **Exclusions preserved:** third-party Python is not ported (NoteDiscovery, Basic Memory, `NOTEDISCOVERY_PYTHON`, and
  the FastEmbed/Pi/Claude agent probes). Opt-in test boundaries stay intact (no Hermes, personal vault, or TheOracle
  coupling).
- **Local gate:** Kaggle drafts and self-reviews; the local/orchestrator machine runs `cargo check --workspace`,
  `cargo test --workspace`, and `nix develop -c ./build/check.sh` (or its Rust `xtask` equivalent once ported).

## Script inventory baseline (audit at `2a0b971`)

| Language | Location | Count | Notes |
|---|---|---|---|
| Python | `build/*.py` | 11 | selectors, validation, session helpers, probes |
| Python | `tests/*.py` | 39 | 5 are third-party-runtime probes (Basic Memory/FastEmbed), marked `exclude` |
| Python | tracked total | 50 | 9 already retired with Rust replacements (evidence in `python-to-rust-inventory.md`) |
| POSIX shell | `build/*.sh` | 26 | dev/check/service launchers |
| POSIX shell | `tests/*.sh` | 23 | thin runners plus large standalone check copies |
| POSIX shell | `docker/entrypoint.sh` + inline bash in `.github/workflows/fresh-clone.yml` | 1 + 2 | external entrypoints |
| POSIX shell | tracked total | 50 | |

Baseline detail lives in `documentation/python-to-rust-inventory.md`; P0 extends it to shell scripts and the
architecture map.

## PR 2 phased plan (P0 -> P3)

Each Kaggle session stays small, atomic, and independently verifiable.

- **P0 — Complete script inventory & architecture map (no code changes).** Catalog every project-owned Python file
  (`build/*.py`, `tests/*.py`) and POSIX shell script (`build/*.sh`, root/CI scripts) with:
  `file | language | role | callers | inputs/outputs | platform & security notes | target owner (core crate vs xtask vs Rust test) | parity/test requirement | disposition`.
  Confirm single-source-of-truth placement (Decision A: `sot-selectors` owns all rule/skill selection; `sot-engine` owns
  setup/seeding/lifecycle; `xtask` only exposes CLI commands and workspace checks).
- **P1 — Core crate consolidation & Rust check entrypoints.** Wire `sot-selectors` cleanly into both `sot-engine`
  and `xtask` with parity verification against legacy selectors (`select_skills`, `select_rules`). Port
  repository/build checks (`check-rust-*`, `check-rules-budget`, schema/bundle/companion checks) into `xtask` calling
  shared library functions.
- **P2 — Runtime helpers, POSIX shell replacement & test suite ports.** Port public session/archive/mirror helpers
  (`public-session-*`, `prepare-public-generation`, `verify-public-archive`, `public-mirror-content-contract`) with
  fail-closed security parity. Replace remaining project-owned `.sh` build/check scripts with `cargo xtask` subcommands
  and update CI/Nix callers. Port Python test suites (`tests/*.py`) into Rust unit/integration tests while keeping
  opt-in boundaries intact.
- **P3 — Parity evidence, dead-script removal & gate closure.** Verify parity evidence for every slice, delete
  superseded `.py` and `.sh` files and stale references (`__pycache__`, `.ruff_cache`, etc.), and close Phase 5 gates.

## Rules (non-negotiable)

- No Python wrapper hidden behind a Rust command; no logic added to `.sh` launchers.
- No secrets in repo/prompts/logs/commits.
- `notes/` is public demo/seed content.
- Third-party Python not ported: NoteDiscovery, Basic Memory, `NOTEDISCOVERY_PYTHON`.
- A check with no Rust replacement is "unable to run" (do not run Python to fill the gap).

## P0 task brief (first)

- **Goal:** extend the migration map to all project-owned non-Rust scripting so PR 2 ports have no drift, no missed
  callers, and a fixed owner per script (migration §1 + PR 2 architecture rules).
- **Scope in:** `build/*.py` (11) + `tests/*.py` (39) project-owned files; `build/*.sh` (26) + `tests/*.sh` (23) plus
  `docker/entrypoint.sh` and the inline CI bash in `.github/workflows/fresh-clone.yml`; third-party Python exclusions
  noted.
- **Scope out:** no code port, no deleting Python or shell, no running Python or shell as a check.
- **Deliverable:** updated `documentation/python-to-rust-inventory.md` (add the shell inventory and the architecture
  map sections).
- **Columns:**
  `file | language | role | callers (files/commands) | inputs/outputs | platform/security notes | target owner (core crate / xtask / Rust test) | tests-parity needed | disposition (port/retire/doc-only/exclude)`.
- **Must include:** the Decision A statement and the PR 2 architecture rules above, restated as constraints on the map.
- **Context:** `AGENTS.md`, `documentation/python-to-rust-inventory.md`,
  `documentation/python-to-rust-interim-phase.md`, `documentation/rust-cross-platform-migration-handoff.md`,
  `ROADMAP.md` (Phase 5), `xtask/src/bin/select_skills.rs`, `controller/selectors/src/`, `build/select-skills.py`,
  `build/select-rules.py`.
- **Local gate for code PRs:** `nix develop -c ./build/check.sh` plus task-specific cargo checks (`cargo check
  --workspace`, `cargo test --workspace`).

## Roles

- **TheOracle (coordinator):** owns prioritization, task selection, and Kaggle session start/stop decisions.
- **Kaggle GPU worker:** drafts/reviews code/docs using SOT rules from the repo; produces patch/diff + risks + local
  checks. No compile gate.
- **Local orchestrator/agent:** prepares task brief, applies/reviews result, runs local gates, commits, pushes branch,
  opens PR.

## Kaggle Session Flow

1. Start notebook (GPU T4 x2, Internet on). Set `USE_GPU_MODEL = False` for non-model tasks.
2. Paste task brief/config; run cells; produce patch/diff + risks.
3. Diff review is a separate cell with its own generation budget; outputs land in `/kaggle/working/`.
4. Save output to `/kaggle/working` + Save Version.
5. Stop session (saves quota).
6. Local orchestrator applies changes, runs gates, commits, pushes PR.
