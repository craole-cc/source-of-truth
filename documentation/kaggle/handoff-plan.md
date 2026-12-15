# Kaggle Worker Handoff Plan

## Status (2026-12-15)

- Local SOT synced: `main` = `origin/main` at `2504cff` (clean).
- Kaggle worker docs are on branch `docs/kaggle-worker` (PR #1).
- Coordination owner: TheOracle server/session (this document is the handoff).

## Decisions

- **Compute:** Kaggle **GPU T4 x2** (2× 16 GB, separate cards), not TPU. ~30 GPU hrs/week shared quota (resets Sat 00:00 UTC), 12 hr max session. No real pause: stop the session to save quota.
- **Selector architecture (Decision A):** one shared Rust selector library for rules + skills, used by controller and xtask. No duplicated selector logic (no drift).
- **Boundaries:** `content/` is public demo/seed content. Never put real secrets/tokens in repo, prompts, logs, or commits. GitHub token only via Kaggle Secret when push-from-Kaggle is used.

## Roles

- **TheOracle (coordinator):** owns prioritization, task selection, and Kaggle session start/stop decisions.
- **Kaggle GPU worker:** drafts/reviews code/docs using SOT rules from the repo; produces patch/diff + risks + local checks. No compile gate.
- **Local orchestrator/agent:** prepares task brief, applies/reviews result, runs local gates, commits, pushes branch, opens PR.

## Roadmap-Guided Plan

Roadmap = acceptance/evidence. Python→Rust migration = execution path. Phase 5 remains the gate before Phase 7 (Phase 4 fresh-machine gate remains deferred by owner direction).

| Slice | Scope | Roadmap / migration | Done when |
|---|---|---|---|
| P0 | Python inventory + decision log | migration §1, Phase 5 | `documentation/python-to-rust-inventory.md` lists every project-owned `build/*.py` + `tests/*.py` (59 files) with owner/callers/IO/platform-security/Rust replacement/tests/disposition; records Decision A. |
| P1 | Shared selector library + `select_skills` parity | Phase 5b/5c, migration §3 | One Rust lib used by xtask (+ controller when wired); parity vs `build/select-skills.py`; Python retired only after parity evidence. |
| P1 | `select_rules` port in same lib | Phase 5b | Same shared lib, no second implementation; parity evidence before Python retirement. |
| P1 | Rust check entrypoints | Phase 5b enforce mechanically | `check-rust-{api,entry-points,public-prelude,error-exports}`, `check-rules-budget`, bundle/companion/schema checks ported to Rust/xtask; `.sh` launchers remain thin. |
| P2 | Runtime helper ports | Phase 5c / Phase 6 safety | `public-session-*`, `prepare-public-generation`, `verify-public-archive`, `public-mirror-content-contract` ported with fail-closed/security parity. |
| P2 | Test ports | Phase 4/5 evidence | `tests/*.py` behavior/fixtures moved to Rust tests; opt-in boundaries preserved; exclusions kept (no Hermes/personal vault/TheOracle). |
| P3 | Close open Phase 5 gates + cleanup | Phase 5/8 | Evidence recorded per gate; superseded Python refs removed only after Rust replacement + caller updates. |

## Rules (non-negotiable)

- No Python wrapper hidden behind a Rust command; no logic added to `.sh` launchers.
- No secrets in repo/prompts/logs/commits.
- `content/` is public demo/seed content.
- Third-party Python not ported: NoteDiscovery, Basic Memory, `NOTEDISCOVERY_PYTHON`.
- A check with no Rust replacement is “unable to run” (do not run Python to fill the gap).

## P0 Task Brief (first)

- **Goal:** Build the migration map so Python→Rust ports have no drift/missed callers (migration §1).
- **Scope in:** `build/*.py` (16) + `tests/*.py` (43) project-owned files; third-party Python exclusions noted.
- **Scope out:** no code port, no deleting Python, no running Python as a check.
- **Deliverable:** `documentation/python-to-rust-inventory.md`.
- **Columns:** `file | role | callers (files/commands) | inputs/outputs | platform/security notes | Rust replacement (xtask/lib/controller/test) | tests/parity needed | disposition (port/retire/doc-only)`.
- **Must include:** Decision A statement.
- **Context:** `AGENTS.md`, `documentation/python-to-rust-interim-phase.md`, `documentation/rust-cross-platform-migration-handoff.md`, `ROADMAP.md` (Phase 5), `xtask/src/bin/select_skills.rs`, `build/select-skills.py`, `build/select-rules.py`.
- **Local gate for code PRs:** `nix develop -c ./build/check.sh` plus task-specific cargo checks.

## Kaggle Session Flow

1. Start notebook (GPU T4 x2, Internet on).
2. Paste task brief/config; run cells; produce patch/diff + risks.
3. Save output to `/kaggle/working` + Save Version.
4. Stop session (saves quota).
5. Local orchestrator applies changes, runs gates, commits, pushes PR.
