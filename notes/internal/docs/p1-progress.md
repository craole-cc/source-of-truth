---
id: project-p1-progress
type: project
title: P1 Progress — Visibility
created: 2026-12-15
modified: 2026-12-15
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [documentation]
---

# P1 Progress — Visibility

Status legend: DONE (merged) / OPEN (PR pending) / WIP (local only)

| PR / commit | Phase | Files | State |
|---|---|---:|---|
| PR #8 — `69c1c3f` → squash `a715f06` | M1 flag truth: `api::Visibility` + placement rule removed + schema pending* | 8 | DONE |
| PR `p1/m2-content` — `7f551b1` (M2a) + `3c5b1f3` (M2b) | M2 flag-based projections: content crate + selector→flag switch | 19 | DONE (squash #9 = `c86ac22`) |
| `a6b0dc5` on `p1/m2-content` (new PR) | export-tree macro adoption in `content` (prelude-macros rule, selectors layout) | 5 | DONE |
| PR `p1/m3-docs` — `bbc9ef2` (M3a) + `d73aeed` (M3b) | M3 D9: 26 docs → `notes/internal/docs/` + schema §Visibility (§2.5) + help-subset seeding (12) | 38 | DONE (squash #11 = `bf4c0f1`) |
| PR #12 `p1/m4-validator` — `d9aa721` (M4a) + `5688278` (M4b) + `eabd1a4` (gate fix) | M4 validator port: `content::validate` + xtask CLI, callers rewired, shell validator deleted | 16+1 | DONE (squash #12 = `fe5c3de`) |

\* M1 as committed covers: the `api` crate (Visibility enum, parse/fail-closed,
5 tests), selectors routed through it, the validator placement-rule removal
(absent → private default; unknown-value/symlink/field checks kept), and the
`tests/validate-vault.sh` rewrite (placement cases → flat-vault acceptance +
absent + unknown-value cases; harness fix — the suite was orphaned and broken).
The `documentation/schema.md` §Visibility rewrite lands in M3 with the doc
migration (D9), per the P1 plan.

Validation for `69c1c3f`: `cargo check`/`clippy` workspace green (--locked),
`cargo test -p api` 5/5, `-p selectors` 5/5, `-p xtask` green except the
documented tokenizer env failure, workspace tests green except the documented
bwrap env failure (`engine` broker deadline test asserts `bwrap` availability),
`./tests/validate-vault.sh` full suite EXIT=0, `./build/validate-vault.sh` real
vault 34 entries valid, `check-brand` 238/131/0, `cargo fmt -p api` applied.

## M2 (PR `p1/m2-content`, base `main` = `a715f06`, squash on merge)

- **M2a `7f551b1`** — `content` crate: strict saphyr frontmatter contract
  (visibility/id/type, fail-closed errors, 256 KiB/10k-node/depth-32 caps),
  `select_entries` flag selection with directory-closure asset rule,
  symlink/gitlink rejection, export-ignore/export-subst rejection,
  `Staged{repository_path, staged_path}` layout, `materialize()`/`select()`,
  `public-files` bin (`--output`/`--pathlist`/`--public-area`), 15 tests.
- **M2b `3c5b1f3`** — selector→flag switch for all three callers:
  `build/agent-mirror.sh` public mode stages from the bin (archive/symlink
  checks dropped; bin owns messages), `build/verify-public-archive.py` takes
  `--public-paths` (else computes via content) with synthesized
  `public_tree_id` (bottom-up mktree, dir records in manifest),
  `build/prepare-public-generation.py` stages via bin (no `git archive`),
  engine passes an in-process pathfile (`write_public_pathfile`) so verify
  never nests cargo under `cargo test`, fixtures across
  `tests/{agent-mirror,verify-public-archive,prepare-public-generation}.sh`,
  `test_prepare_public_generation.py`, `public-session-helper-guarded-probe.py`
  and broker.rs (`hidden.md`, rule fixture) now emit valid flagged frontmatter.

Validation for M2: `cargo check --workspace --all-targets --locked` green,
workspace `clippy -D warnings` green, `cargo test -p content` 15/15,
`cargo test -p engine --lib` 265 pass (only documented bwrap failure),
`tests/prepare-public-generation.sh` 6/6, `tests/verify-public-archive.sh`
EXIT=0 (sha1+sha256+root-vault), `sh -n` on all four shell files,
`build/validate-vault.sh` 34 entries, `check-brand` 0 errors,
`check-rules-budget` = documented TIKTOKEN env failure,
`check-rust-api` fails identically on clean HEAD (web-topcoat, pre-existing).
`tests/agent-mirror.sh` = CI-only (no bwrap in sandbox).

## M4 (PR #12 `p1/m4-validator`, base `main` = `d8ba332`, squash on merge)

- **M4a `d9aa721`** — `content::validate` port of `build/validate-vault.sh`
  (walk/prune/required-9 frontmatter/secrets/backup/asset closure via
  `validate-skill-bundles.py` + `check-skill-companion-bodies.py`
  subprocesses at `CARGO_MANIFEST_DIR/../build`), `xtask --bin validate-vault`
  (usage exit 2, `PRJ_ROOT` fallback), suite → `content/tests/validate_vault.rs`
  (44) + `xtask/tests/validate_vault_cli.rs` (4); output contract
  `N violation(s)` / `vault: N entries valid`; parity with the shell oracle
  IDENTICAL (60 entries). 8 files, +3002.
- **M4b `5688278`** — callers rewired: `build/check.sh`,
  `build/vault-commit.sh` (fixture-binary fallback, fail-closed),
  `tests/vault-migration.sh`, `tests/select_skills.py` (VALIDATE_VAULT const)
  → cargo run; engine `vault/validation.rs` → in-process
  `content::validate` (spawn_blocking + 60 s timeout, BACKUP_DIRS dropped);
  `tests/vault-commit.sh` builds the binary (dropped .sh/.py copies);
  README/CONTRIBUTING/6 internal docs; **deleted**
  `build/validate-vault.sh` (501) + `tests/validate-vault.sh` (1055).
  16 files, +85/−1622.
- **`eabd1a4`** — pre-existing fixes found while gating:
  `content/src/projection.rs` symlink/gitlink refusal scoped to candidates
  (agent-mirror red since M2); vault-migration placement expectations
  removed by M1 (red on main since PR #8) → legacy layout now asserts
  valid. +27/−2.

Validation for M4: ws clippy `-D warnings` 0; content 7+8+44; xtask 8+4
(documented TIKTOKEN); engine 265/1 (bwrap baseline) + validation test;
`validate-vault` 60 entries; `check-brand` **242/131/0** (script deleted);
full `PRJ_ROOT=$PWD sh build/test.sh` = all suites green except documented
nix-tool absences (rumdl, watchexec, bwrap, TIKTOKEN, nix, nightly
macros-proc, notediscovery runtime); vault-commit's validator path
verified manually in both dispatch branches (cargo + fixture binary).

## Next

- **M4 done** (squash #12 = `fe5c3de`): validator port complete; helper `.py` files
  (`validate-skill-bundles.py`, `check-skill-companion-bodies.py`) survive
  on their own port tracks as subprocesses.
- **P2a + P2b done** (squash #13 = `937383f`): `api` crate core
  (Visibility/Entry/Draft/Hit/Query, principals + default grants,
  `gate()` fail-closed, ApiError, dyn `Store`, `Guarded<S>`) and
  working-tree CRUD moved into `content` — `content::working`
  (read/edit/save/delete/overlay/search over api types) +
  `content::diff3` (§3.6 merge: strict CAS / auto-merge / structured
  409) + `delete_entry` (§3.7); engine `service.rs` rewired, engine
  `vault/working.rs` deleted. Also repaired agent-mirror's public-only
  races (global-attributes rustup pass-through; mktree-based tamper).
- **P2c done** (squash #14 = `ecfe31e`): the Store boundary is the
  only way pages touch entries. Three commits — content
  `create_entry`/`set_visibility` (+ `split_markdown` pub,
  `REQUIRED_FIELDS` pub(crate)); api `Guarded::save` gates on the
  entry's current visibility (draft claim decides creates only);
  engine `impl Store for VaultService/SetupService`, `VaultSearch`
  shrinks to setup/validate/connection, topcoat handlers take
  `Extension<Guarded<dyn Store>>` + owner principal (editor drafts via
  `store.read` + `split_markdown`, save form has no visibility input,
  conflict UX unchanged), web-shared entry payload types + trait entry
  methods deleted, tests split MockVault (setup) / MockStore (entries).
  Gates: clippy -D warnings clean; content 38+8+44, api 19,
  web-shared 2, engine 255 (+1 pre-existing broker timing fail),
  topcoat 28, cli 31; brand 241/131/0; validator 60 entries valid.
- **P2d done** (squash #15 = `be148ad`): `api` feature `http` — the
  §3.4 `/api/v1` axum router over `Guarded<dyn Store>` (whoami,
  search, entries CRUD with If-Match/If-None-Match, visibility PATCH,
  admin/refresh, status; `{ error: { code, message } }` envelope; 428
  without If-Match, 409 stale, 304 polling, anonymous fail-hidden 404,
  non-admin 403), `Phase`/`Status` gained serde, topcoat merges the
  router into `local_router` beside the pages (owner principal; token
  middleware deferred to P3). api 28, topcoat 29 tests.
- **P2 COMPLETE** (P2a `79afcca` + P2b `fbc5582` + agent-mirror
  `46130a8` squash #13; P2c squash #14 `ecfe31e`; P2d squash #15
  `be148ad`). Next phase: **P3 tokens** (`client` feature, §4.1 —
  token mint/list/revoke in CLI, hashed storage, Bearer middleware
  resolving `Principal`), then P4–P5.
- **P3a done** (squash #16 = `5a48c0e`): §4.1 tokens — `api` gains the
  `client` feature: `tokens.rs` (opaque `v1.<id>.<secret>` minting,
  sha256-hashed `tokens.json` beside the config, 0600 + atomic tmp/rename,
  `last_used` touch coalesced at 300 s), `principal.rs` scope grammar
  (`read|write:<public|internal|private>` + `admin`, comma-separated,
  `Scopes::anonymous()` CLI default), uniform 401 `unauthorized` for
  malformed/unknown/revoked/absent-store credentials (no existence
  oracle), and the `Bearer` middleware as the **sole writer** of
  `Extension<Principal>` over `router(store, principal, tokens)`;
  `configuration::tokens_path` (explicit → env_file → env_home →
  platform, `tokens.json` beside the selected config); CLI
  `token create|list|revoke` (bare opaque mint on **stdout**, metadata
  on stderr INFO, 0600 file); §3.4 gate bypass so `Authorization:
  Bearer` reaches `/api/v1*` while `/api/v1beta` and header-less
  requests stay 404 (page gate, after the Host check — Bearer is not
  browser-attachable, so not CSRF-able); config threaded
  `run_with_paths → serve_desktop → serve_on_dynamic → local_router`
  (store beside the startup config; no config → presented credential
  fails closed). Gates: ws clippy `-D warnings` **0**; api 24 (46
  `--all-features`), configuration 23+2, cli 34, topcoat 31, engine
  255 (+1 pre-existing broker timing, 3 ignored); brand 242/131/0;
  validator 60 entries valid; smoke `token create|list|revoke` (bare
  opaque stdout, exit 0/1, 0600 perms).
- **P3b done** (squash #17 = `54d54a8`):
  §4.2 MCP/stdio tools — `cli mcp install [--print] [client]` writes the
  client's configuration with `command` = the stable stdio launcher and
  injects a credential (`--token` override; otherwise minted per client
  with the §4.1 default tool grant `read:public,read:internal,write:internal`,
  `--scope` overrides; `--token` and `--scope` conflict); `cli mcp verify`
  exits 0 only when the configuration points at the launcher, otherwise
  the client's own status detail, exit 1; the Connect page and
  `--print` render the same `web_shared::content::client_snippets`
  (codex/pi/hermes×2/copilot/vscode — vscode = portable workspace
  `.mcp.json` with top-level `mcpServers`, never the deprecated `servers`
  key), so one implementation serves two surfaces. The mint happens inside
  `client_action` behind `InstallCredential::{Provided,Mint,None}`, after
  the phase checks, so a refused install never revokes a token a client is
  already using. The generated launcher re-serializes every forwarded
  request with `authorization: Bearer <{ENV_PREFIX}_TOKEN>` (size rechecked
  against `MAX_REQUEST_BYTES`), and the owner broker verifies that header
  to a `Principal` and runs it through `api::gate(Read, Internal)` — the
  §3.3 single decider — before any dispatch; OpenBot keeps its
  peer-credential gate and the public broker its verified-generation
  gate (both `tokens: None`). Gates: engine 261 (+1 pre-existing bwrap,
  3 ignored), cli 36, clippy engine/cli **0**, fmt at baselines (broker
  10, service 4, connect 10, topcoat 7), validator 60 entries valid,
  brand 244/131/0; smoke `mcp install copilot` (mint + 0600 store +
  `env.APP_TOKEN` written, idempotent re-install mints nothing),
  `mcp verify`, `--print` (all six labelled / one bare), injection both
  ways, gate both ways. **Follow-up squash #18 = `f4b5d4e`** (found in
  local testing): the gate also rejected the app's own connection checks —
  Connect page `Verify connection` (`verify_client`) and the Hermes
  install check (`verify_hermes_launcher`) spawn the launcher without a
  credential. Both now present one: `verify_client` mints the default tool
  grant under the recycled name `connect-verify` (only when a store
  exists, matching the broker's gate condition), `verify_hermes_launcher`
  presents the token the config is about to carry;
  `connection_checks_accept_the_app_broker` now runs gated and asserts
  credentialed-pass ×2 + credential-less-refused.
- **Issue #19 done** (branch `ui/shared-topnav`, PR **#20**): one shared
  topnav + footer on every local page, Connect styling aligned. Chrome
  extraction first: the design tokens (`:root` incl. `--topbar-*`),
  `.topbar`/`.nav-cluster`/`.nav-item`/menu/drawer/brand/skip-link and the
  whole `.site-footer` moved out of `home.css` (3186→2507 lines) into the
  shared `app.css` (89→808) that every page loads through
  `ROUTE_STYLESHEET`; home now links app.css before home.css so its
  cascade is unchanged. Then the seven hand-rolled
  `<header class="vault-header">` blocks (setup, adoption preview, adopt,
  search, connect, entry, editor), the bare setup-result/starter/
  validation pages, and the notes page all render `site_header` +
  `site_footer` — chrome sits outside `.vault-shell` so the full-bleed
  topbar/footer span the viewport exactly as on home; `notes_available`
  threads from the per-request `Extension<Option<String>>`,
  `private_session = true` throughout. The shared topbar gains the
  destinations the old headers carried (Private home, Adopt a
  repository, Connect an app) behind `private_session` — labels and
  `ADOPT_ROUTE` moved into `web_shared::content::vault_search` next to
  the connect route — extracted to `topbar_private_links` for clippy's
  100-line cap. Dead `.vault-header`/`.header-actions`/`.site-header`/
  `.header-link`/`.notes-header` rules dropped from vault.css, app.css
  and notes.css; `/vault/status` deliberately stays a fragment
  (status.js injects it into `#vault-index-status`). **`/docs` now
  serves the shared chrome too** (`71b3e94`): `splice_docs_chrome`
  replaces the export's own header/footer with `site_header`/
  `site_footer` inside the served route, injects `ROUTE_STYLESHEET` +
  `ROUTE_THEME_SCRIPT`, and the local router gains `home::local_docs`
  (private-session topbar) — the static `docs.html` file stays
  self-contained. PR #20 = four commits (`f1a7930`, `1dd9f49`,
  `de1bf13`, `71b3e94`), status comment on the issue. The owner
  extended the header/footer requirement to `/docs` only:
  **`/presentation` stays standalone → issue #21**. Gates: workspace
  tests pass except the two documented host-env failures (bwrap,
  TIKTOKEN); web-topcoat 31; clippy web-topcoat + web-shared **0**;
  fmt at baselines (vault 7, layout 1 — pre-existing; notes/home 0).
- **GitHub workflow unblocked without Python**: new
  `cargo run -p xtask --bin github -- {issue-list | issue-create |
  issue-comment | pr-create}` (reqwest blocking; token from
  `GITHUB_TOKEN` or the PAT in `~/.git-credentials`, never printed;
  `--dry-run` supported; 9 unit tests; clippy + fmt clean). Used it to
  file **#21** (presentation chrome decision), **#22**
  (`check-rust-api` red — re-verified 2026-12-15: web-topcoat passes;
  the violations are api/cli/configuration/content/engine), **#23**
  (format sweep: 114 rustfmt diffs across 44 tracked files) and to
  comment on #19. Repo has **no milestones** — issues labeled only.
  ROADMAP.md gains an implementation-status note; handoff + design
  notes now live **in the vault** per the M3 layout —
  `notes/internal/docs/{shared-topnav-handoff,p1-progress,p0-progress,architecture}.md`
  (typed entries with schema frontmatter: handoff→procedure, these
  logs→project, design→decision) so any agent on any system picks the
  work up from a clone through vault search, the web UI, or the
  broker. The P0 patch archive stays at `.docs/design/patches/` —
  patches are not Markdown entries.
- **M3 done** (`p1/m3-docs` merged as #11): migration decisions —
  layout `notes/internal/docs/` flat; types mapped onto existing
  vocabulary (design→decision, handoffs/how-tos→procedure,
  references/baselines→fact, phase5-work→project); seed set = 12
  non-handoff reference docs (schema, agent-access, agent-write-path,
  rule-selection, skills, skill-bundles, notediscovery,
  public-mirror-content-contract, public-broker-design/operator,
  dots-rule-sources, vault-migration). `documentation/` now =
  presentation/ + kaggle notebook artifacts.
- Do NOT run `cargo fmt -p engine` (churned 14 unrelated files again —
  reverted); only format files you own end-to-end.

## Carried context

- Branch `p1/m2-content` from `origin/main` = `a715f06` (PR #8 squash);
  `p1/m1-visibility` kept locally (pre-squash M1 + M2a history).
- Push recipe: PAT persisted at `~/.git-credentials` (600, snapshot-excluded)
  with `git config credential.helper store` — **user instruction: keep it
  until they revoke it at the end of the work; do not delete after pushes**.
- Workspace test gate: the two documented host-env failures (bwrap,
  TIKTOKEN_CACHE_DIR) are not chased. `check-rust-api` fails repo-wide
  (api/cli/configuration/content/engine error-export violations;
  web-topcoat itself passes all three sub-checks) → issue #22.
- `cargo fmt` only with `-p <pkg>`: bare `cargo fmt --all` reformats
  half the repo (rustfmt differs from the committed treefmt style).
