# Kaggle Worker Handoff Plan

## Status (2026-12-15)

- Kaggle worker docs are on `main` (commit `ddff7ef`); this hardening pass runs on branch `docs/kaggle-hardening`,
  cut from `origin/main` at `778d81f`.
- Current tree after the `controller` -> `engine` rename (`778d81f`): `controller/engine/` is `sot-engine`,
  `controller/selectors/` is `sot-selectors` (unchanged path; confirmed in the root `Cargo.toml` workspace
  dependencies). The seeded vault is `content/`.
- Kaggle kernel: `https://www.kaggle.com/code/craole/source-of-truth` (`kernel-metadata.json` aligned to this id).
- PR 2 scope is expanded beyond Python: **all project-owned non-Rust scripting (Python + POSIX shell) -> Rust**.

## Decisions

- **Compute:** Kaggle **GPU T4 x2** (2× 16 GB, separate cards), not TPU. ~30 GPU hrs/week shared quota (resets Sat
  00:00 UTC), 12 hr max session. No real pause: stop the session to save quota. Drafting runs a ~30B-class coder
  (4-bit, split across both cards). Non-model tasks set `USE_GPU_MODEL = False` so the model cells are skipped.
- **Selector architecture (Decision A):** one shared Rust selector library for rules + skills, used by `sot-engine`
  and `xtask`. No duplicated selector logic (no drift). The library is `controller/selectors/` (`sot-selectors`, per
  the root `Cargo.toml`); the xtask `select-skills` binary is the starting point to fold in, not a parallel
  implementation to keep.
- **Worker never pushes:** Kaggle returns `changes.patch`; the local orchestrator applies, gates, commits. No GitHub
  token on Kaggle, no push cell.
- **Boundaries:** `content/` is public demo/seed content. Never put real secrets/tokens in repo, prompts, logs, or
  commits.

## What goes to Kaggle

- Small, self-contained ports where the Python source, the Rust target and the rules fit in about 15k tokens
  (`MAX_PROMPT_CHARS`), with `ALLOWED_PATHS` set narrowly and `TARGET_FILES` holding the exact files.
- Security-parity ports and anything cross-crate stay local: they need the full gate and review, not a 30B first
  draft.
- Deterministic work (inventories, greps, audits, P0) runs on this machine, never on Kaggle.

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
- **Local gate:** Kaggle drafts; the local/orchestrator machine runs `cargo check --workspace`, `cargo test
  --workspace`, and `nix develop -c ./build/check.sh` (or its Rust `xtask` equivalent once ported).

## Script inventory baseline (re-audited at `778d81f` with `git ls-files`)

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

Each unit stays small, atomic, and independently verifiable. P0 runs **locally** (`git ls-files`, grep, reads);
Kaggle never sees it.

- **P0 — Complete script inventory & architecture map (no code changes, runs local).** Catalog every project-owned
  Python file (`build/*.py`, `tests/*.py`) and POSIX shell script (`build/*.sh`, root/CI scripts) with:
  `file | language | role | callers | inputs/outputs | platform & security notes | target owner (core crate vs xtask vs Rust test) | parity/test requirement | disposition`.
  Confirm single-source-of-truth placement (Decision A: `sot-selectors` owns all rule/skill selection; `sot-engine`
  owns setup/seeding/lifecycle; `xtask` only exposes CLI commands and workspace checks).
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
- No secrets in repo/prompts/logs/commits. The worker never holds a GitHub token and never pushes.
- `content/` is public demo/seed content.
- Third-party Python not ported: NoteDiscovery, Basic Memory, `NOTEDISCOVERY_PYTHON`.
- A check with no Rust replacement is "unable to run" (do not run Python to fill the gap).

## P0 task brief (local, first)

- **Goal:** extend the migration map to all project-owned non-Rust scripting so PR 2 ports have no drift, no missed
  callers, and a fixed owner per script (migration §1 + PR 2 architecture rules).
- **Scope in:** `build/*.py` (11) + `tests/*.py` (39) project-owned files; `build/*.sh` (26) + `tests/*.sh` (23) plus
  `docker/entrypoint.sh` and the inline CI bash in `.github/workflows/fresh-clone.yml`; third-party Python exclusions
  noted.
- **Scope out:** no code port, no deleting Python or shell, no running Python or shell as a check.
- **Deliverable:** updated `documentation/python-to-rust-inventory.md` (add the shell inventory and the architecture
  map sections).
- **Columns:** `file | language | role | callers (files/commands) | inputs/outputs | platform/security notes | target owner (core crate / xtask / Rust test) | tests-parity needed | disposition (port/retire/doc-only/exclude)`.
- **Must include:** the Decision A statement and the PR 2 architecture rules above, restated as constraints on the map.
- **Context:** `AGENTS.md`, `documentation/python-to-rust-inventory.md`, `documentation/python-to-rust-interim-phase.md`,
  `documentation/rust-cross-platform-migration-handoff.md`, `ROADMAP.md` (Phase 5), `xtask/src/bin/select_skills.rs`,
  `controller/selectors/src/`, `build/select-skills.py`, `build/select-rules.py`.
- **Local gate for code PRs:** `nix develop -c ./build/check.sh` plus task-specific cargo checks (`cargo check
  --workspace`, `cargo test --workspace`).

## Roles

- **TheOracle (coordinator):** owns prioritization, task selection, and Kaggle session start/stop decisions.
- **Kaggle GPU worker:** drafts whole-file changes inside `ALLOWED_PATHS` using SOT rules from the repo; exports
  `changes.patch`. No compile gate, no token, no push.
- **Local orchestrator/agent:** prepares task brief, applies/reviews the patch, runs local gates, commits, pushes
  branch, opens PR.

## Kaggle Session Flow

1. Start notebook (GPU T4 x2, Internet on). Set `USE_GPU_MODEL = False` for anything the orchestrator can do locally.
2. Set the config cell: `TASK_GOAL`, `TASK_SCOPE`, `ACCEPTANCE`, `ALLOWED_PATHS` (narrow), `TARGET_FILES` (full
   sources in and out), `RULE_FILES`, `CONTEXT_FILES`; the prompt is size-capped (`MAX_PROMPT_CHARS`, ~15k tokens).
3. Run cells in order: GPU check -> clone/pull (branch cut from `main`) -> load rules/targets -> load model -> draft
   -> apply inside the allow-list -> export `changes.patch`. Self-review is opt-in (`RUN_SELF_REVIEW`); the local gate
   is the real check.
4. After **Save Version**, fetch with `kaggle kernels output craole/source-of-truth -p ./kaggle-out`, then
   `git apply --check kaggle-out/changes.patch` locally.
5. **Stop the session** (saves quota).
6. Local orchestrator applies changes, runs gates, commits, pushes PR.