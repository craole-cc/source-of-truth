---
id: project-p0-progress
type: project
title: P0 Brand-Neutral Migration — Progress & Handoff
created: 2026-12-15
modified: 2026-12-15
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [documentation]
---

# P0 Brand-Neutral Migration — Progress & Handoff

Status as of 2026-12-15. Branch **`p0-brand-neutral`** in the workspace repo
(`/home/user/source-of-truth`), base commit `af565c5`. **8 phase commits, 262
files changed (+2191/−1836), working tree clean.**

## How to review or apply manually

- **Per phase (recommended):** `.docs/design/patches/0001…0008-*.patch` — one patch
  per phase, in order. Apply with `git am 0001-*.patch …` on a checkout at
  `af565c5`, or read them side-by-side.
- **File-by-file per phase:** `git show <hash>` in the repo, or the table below.
- **Everything at once:** `git diff af565c5..HEAD`.

## Phases (each = one commit = one patch)

| # | Patch | Commit | Files | What it did |
|---|-------|--------|-------|-------------|
| 1 | 0001 | `2d39da2` | 81 | **O6** — rename vault dir `content/` → `notes/` (D10, §7 P0) |
| 2 | 0002 | `e50f367` | 102 | **R5** — brand-free package/crate names (`sot-*` → role names), MCP tool names, broker prefixes |
| 3 | 0003 | `cabfa3e` | 41 | **R2** — `configuration::env/env_os/env_key/external` single env-access point; all `SOT_*` reads converted |
| 4 | 0004 | `c135811` | 9 | **test repairs** — workspace-root path fixes from the `controller/` restructure |
| 5 | 0005 | `0f9e02c` | 26 | **R3/R4** — build.rs derives brand values from `workspace.metadata` (name, slug, env_prefix, URLs, prefixes) |
| 6 | 0006 | `4055cdd` | 77 | **M5** — every display string derives from configuration; 17 SVGs de-prefixed; backup dirs derived (legacy `sot-backup` accepted) |
| 7 | 0007 | `ddd0285` | 35 | **M7** — env/deployment layer: `env_prefix` `SOT→APP`, docker/compose/nix/desktop/`SOT_*` env sweep (legacy migration markers still accepted) |
| 8 | 0008 | `4b7a36b` | 34 | **M6** — `check-brand` xtask gate wired into `build/check.sh` (§1.6) + clippy `-D warnings` green |

## Post-merge follow-ups (both pushed, key kept for today's pushes)

- **`chore/drop-cargo-alias` (`4bbd6c4`)** — removes
  `.cargo/config.toml` (the `cargo xtask` alias): `cargo run -p xtask --bin
  <command>` is the real interface and `build/check.sh` already calls it that
  way; the alias file was one more source of truth. The active rule in
  `notes/public/rules/source-of-truth/scripting.md` was updated to match;
  historical kaggle plan docs keep their aspirational wording.
- **`chore/nix-version-from-metadata` (`c650e00`)** — the Notediscovery fork
  version suffix is no longer a literal (`+sot1` → `+app1` was just a renamed
  token): `build/notediscovery.nix` now reads
  `workspace.metadata.application.slug` from Cargo.toml at nix evaluation
  (`builtins.fromTOML`, same early read `rust.nix` already does) and builds
  `upstream+<slug>1`; assert message + docs updated. Note: `nix` is not
  available in this sandbox — the file was reviewed but `nix fmt`/eval must
  run in CI or a nix-enabled checkout.

## Validation state

- `cargo check --workspace --all-targets --locked` ✅
- `cargo clippy --workspace --all-targets --locked -- -D warnings` ✅
- `cargo run -p xtask --bin check-brand` ✅ 0 errors (131 warnings = documented
  sunset debt: `build/`+`tests/` sh/py/json until P0b, legacy markers)
- Tests: engine **265 passed / 1 failed / 3 ignored** — the 1 failure is the
  documented host-environment issue (`bwrap` unavailable in this sandbox); the
  other documented env failure is xtask's tokenizer test needing
  `TIKTOKEN_CACHE_DIR` from the pinned nix env. All other crates green
  (configuration 22, macros-proc 6, …).
- Test recipe note: the config env var is now **`APP_CONFIG_HOME`** (was
  `SOT_CONFIG_HOME`): `APP_CONFIG_HOME=/tmp/fresh TMPDIR=/var/tmp cargo test --workspace`.

## Brand rule (enforced by check-brand)

- FORBIDDEN anywhere in code/config surfaces: `SOT`, `sot-`, `sot_`,
  `Source of Truth`, `source-of-truth`, `source_of_truth`.
- WARN-only: legacy compatibility (`sot-backup`, old migration markers,
  `sot-fixtures`/`sot-public` content ids, `public/rules/source-of-truth/…`
  content paths) and sunset surfaces (`build/`,`tests/` `.sh/.py/.json`).
- Skipped by policy: root `Cargo.toml` (brand lives in `workspace.metadata`,
  rebrand = one edit), `app.desktop` (launcher display name), and
  `content/`, `documentation/`, `notes/` (P1 prose).

## What remains (per architecture.md §7)

- **P0 tail — twin deletions (`p0/twin-deletions`, `61e7720`, PR pending):**
  deleted `build/check-rules-budget.sh` (bin now resolves the selected vault
  in-process via `configuration::vault::select_vault_with_config`) and
  `tests/check-rust-api.sh` (pure alias). The §1.8 inventory had marked nine
  more scripts "already ported" — verification proved otherwise (real-rustdoc
  fixture coverage, unwired/stub bins, live callers); architecture.md's table
  was corrected and those die in P0b with their ports. After this merges,
  **P0 is complete.**
- **P0b (~90 scripts by rung):** port sunset `build/`+`tests/` scripts off
  brand tokens (check-brand warnings → 0), then the content-id families
  (`sot-fixtures`, `sot-public`, schema ids) get their final treatment.
- **P1:** Visibility engine, `Principal`+`Scopes` API gate, validator swap,
  projection flag, schema.md, content crate.
- **P2–P5:** api routes/DELETE/diff3/CRUD → tokens → user infra.

Reference: `design/architecture.md` (760 lines) — the approved target design.
