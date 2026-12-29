---
id: procedure-shared-topnav-handoff
type: procedure
title: Shared Topnav Handoff
created: 2026-12-15
modified: 2026-12-15
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [documentation]
---

# Shared Topnav Handoff

Session state for the next chat — 2026-12-15 wrap-up (issue #19 / PR #20). Everything needed to continue
lives in this vault area: companion notes (phase history, PR log, architecture plan) sit alongside this file
in `notes/internal/docs/` (`p0-progress.md`, `p1-progress.md`, `architecture.md`); the P0 patch archive stays
at `.docs/design/patches/` — patches are not entries, and Markdown with YAML frontmatter is the store.
Paths are repo-relative; `PRJ_ROOT` is the checkout root the tooling honors (export it if your shell does
not).

## Current state

- Repo `craole-cc/source-of-truth`; never commit on `main`. **PR #20 merged 2026-12-15** as `cb83139`
  (squash of `ui/shared-topnav`: `f1a7930` → `1dd9f49` → `de1bf13` → `71b3e94` → `7a99d72` → `16b7366` →
  `1e88633` → `5a86db6` → `cdad08b`) and **PR #25 merged** as `6e621f9` (xtask `pr-view`/`pr-merge`).
  **Squash-merges are delegated to the agent** (owner direction 2026-12-15) and run through
  `cargo run -p xtask --bin github -- pr-merge` — squash only, explicit title + message file; rebase and
  merge-commit API merges stay forbidden.
- Issue **#19** open with a full status comment (commits, acceptance map, gates); issues **#21** (presentation
  chrome decision), **#22** (`check-rust-api` red), **#23** (format sweep), **#24** (sandbox container lane)
  filed this session. **No milestones exist in the repo** — issues use labels only
  (`enhancement`/`bug`/`good first issue`). #24's lane is verified end-to-end (Dockerfile.nix gate green on
  the server) — procedure in `notes/internal/docs/sandbox-container-lane.md`; its PR (#26, this branch)
  closes #24 when merged.
- New this session: `cargo run -p xtask --bin github -- …` (issue-list / issue-create / issue-comment /
  pr-create / pr-view / pr-merge) replaces the banned Python/POSIX GitHub scripting; token comes from
  `GITHUB_TOKEN` or the PAT in `~/.git-credentials` and is never printed; `--dry-run` prints the request
  instead of sending it. `pr-merge` is squash-only and requires an explicit `--title` and `--message-file`.
- Containment (owner direction, correcting an earlier `.docs/` detour): handoff and design notes are vault
  entries under `notes/internal/docs/` — the M3 layout (handoffs→procedure, work logs→project,
  design→decision) — typed with schema frontmatter so the validator enforces them and vault search, the web
  UI, and the MCP broker all surface them. No harness-absolute paths anywhere an agent needs to read;
  `PRJ_ROOT` is the portable repo-root indirection.

## What PR #20 delivered (issue #19 acceptance)

1. `header-actions`/chrome markup defined in exactly one place: all chrome CSS (topbar, nav, drawer, brand,
   skip-link, footer, chrome tokens) lives in `assets/styles/app.css` only; `home.css`/`vault.css`/`notes.css`
   carry zero chrome selectors; dead `.site-header`/`.header-*`/`.vault-header*`/`.notes-header` rules removed.
2. Every local route renders the identical `site_header` + `site_footer`: home, all vault routes (chrome
   hoisted outside `.vault-shell`), notes routes, `/vault/connect` (adopts vault.css classes), and `/docs`
   (serve-time splice over the static export in `71b3e94`; the export file itself stays self-contained;
   local router serves `home::local_docs` so the private-session topbar appears). Shared topbar gains
   Private home / Adopt / Connect under `private_session`; `ADOPT_ROUTE`/`ADOPT_LABEL` live in web-shared
   content; `/vault/status` deliberately stays a fragment.
3. `/presentation` is intentionally standalone — the owner extended the header/footer requirement to `/docs`
   only — tracked in **#21**.
4. Visual pass over `/`, `/vault`, `/vault/connect`, `/docs`, `/presentation` — **waived by the owner
   2026-12-15** ("i'm going to trust it's working") after server-side verification of all five routes on
   the merged main (each 200 with exactly one shared topnav + footer + `/styles/app.css`; `/presentation`
   standalone as designed). The owner tests main informally and closes #19 in the UI.

## Verified commands and results (2026-12-15)

Host paths inside commands (`APP_CONFIG_HOME=/home/user/.config-fresh`, `TMPDIR=/var/tmp`) are the exact
values these runs used on this machine, kept as evidence; any writable paths serve on other hosts.

| Command | Result |
|---|---|
| `APP_CONFIG_HOME=/home/user/.config-fresh TMPDIR=/var/tmp cargo test -p web-topcoat` | **31 pass / 0 fail** (includes the `/docs` chrome assertions: `class="topbar"`, `site-footer`, `/styles/app.css`, export `<header>` replaced) |
| `cargo clippy -p web-topcoat -p web-shared --all-targets -- -D warnings` | clean (check `${PIPESTATUS[0]}`, not `$?`, after pipes) |
| `cargo clippy -p xtask --all-targets -- -D warnings` | clean |
| `cargo test -p xtask --bin github` | 9 pass / 0 fail |
| `cargo test -p xtask` | only the documented `tokenizer_uses_pinned_nix_cache` host-env failure |
| `cargo check --workspace` | clean |
| `cargo test --workspace --no-fail-fast` | green except the two documented host-env failures |
| `cargo run -q -p xtask --bin check-brand` | **0 errors** — 245 files, 131 warnings (baseline; `github.rs` briefly caused 8, fixed in `1e88633`) |
| `cargo run -q -p xtask --bin validate-vault` | 64 entries valid (60 before the four docs moved into the vault) |
| `rustfmt --check --edition 2024 <file>` | 0 new diffs on touched files (baselines below) |
| `cargo run -q -p xtask --bin github -- issue-list` | `#19 #21 #22 #23` open; PRs excluded from the listing |
| `cargo run --quiet -p xtask --bin check-rust-api --locked` | **exit 1** — api/cli/configuration/content/engine export violations (web-topcoat passes) → #22 |
| `cargo fmt --check` (read-only) | 114 diffs across 44 tracked `.rs` files → #23 |

## Open PRs / branches

- **PR #26** ← `docs/sandbox-lane` (this branch) — issue #24: `docker/Dockerfile.nix`, the lane procedure,
  the Plan-A bootstrap section below, and these close-out edits. `Closes #24` on merge.
- Recent merges on `main`: #17 → `54d54a8` (P3b broker credential gating), #18 → `f4b5d4e`
  (verify-connection fix), #20 → `cb83139` (issue #19 chrome unification + `/docs` splice + vault
  containment + the github bin), #25 → `6e621f9` (xtask `pr-view`/`pr-merge`).

## Fresh-chat toolchain bootstrap (Plan A)

Fresh sessions ship without `cargo`: `~/.cargo` and `~/.rustup` are snapshot-excluded, so the toolchain
must be rebuilt from this section alone. Probe first — `command -v cargo` — and bootstrap only when missing:

```sh
export PATH="$HOME/.cargo/bin:$HOME/.local/bin:$PATH"
curl -sL -o /tmp/rustup-init https://static.rust-lang.org/rustup/dist/x86_64-unknown-linux-gnu/rustup-init
chmod +x /tmp/rustup-init
/tmp/rustup-init -y --default-toolchain nightly-2026-11-25
. "$HOME/.cargo/env"
cargo --version   # cargo 1.102.0-nightly (ae8f06eb4 2026-11-21)
rustc --version   # rustc 1.102.0-nightly (739adecd4 2026-11-24)
```

Notes: the default rustup profile is required — the gate set runs `cargo clippy … -D warnings` and
`rustfmt --check`, which minimal skips. The pin is rustup's **default toolchain**; the repo has no
`rust-toolchain.toml` — the flake pins the same `nightly-2026-11-25` channel independently via
rust-overlay, and both must stay equal. rustup-init appends `. "$HOME/.cargo/env"` to `~/.profile`, but
the agent's non-login shells still need the explicit `PATH` export above (same trap as `~/.local/bin`).
On an aarch64 host swap the URL's `x86_64-unknown-linux-gnu` for `aarch64-unknown-linux-gnu`.
With the toolchain up, the standard gates run unchanged
(`APP_CONFIG_HOME=… TMPDIR=/var/tmp cargo test -p web-topcoat`, check-brand, validate-vault). The
container-lane alternative (gates on the server instead of here) is
`notes/internal/docs/sandbox-container-lane.md`.

## Three prioritized next steps

1. **Close #19 in the GitHub UI** once the owner's look at main is done — the formal visual pass is waived
   (item 4 above); the merge note is on the issue. Everything else of #19 landed with #20 (`cb83139`).
2. Start **P4** (`notes/internal/docs/architecture.md` §6 Phase 1: public-router auth, sessions, invites,
   rate limit, notes proxy, TLS proxy) the same way #19 ran: issue → branch → gates → PR → owner squash.
3. Triage the new issues: **#22** first (it keeps `.check` red via `build/check.sh:12`), then #23 as a
   format-only PR (take `cargo fmt --check` to zero and add it to gates), then #21 (one decision: splice
   `/presentation` like `/docs`, adopt shared chrome in the export, or bless standalone).

## Gotchas and standing decisions

- **No Python, no POSIX scripts** — ever, in this project. Repeated automation becomes app code or a
  `cargo xtask` subcommand. For GitHub: `cargo run -p xtask --bin github -- {issue-list [--state …] |
  issue-create --title T --body-file F [--label L]… | issue-comment N --body-file F | pr-create --title T
  --body-file F [--base main] [--head B] | pr-view N | pr-merge N --title T --message-file F} [--dry-run]`.
- New or edited files under `notes/` are vault entries: full schema frontmatter is required
  (`notes/internal/docs/schema.md` — id `type-slug` unique vault-wide, `tags` required even if empty-ish,
  dates `YYYY-MM-DD`); `validate-vault` enforces it. Mirror the existing `manual`/`manual` authorship for
  process docs.
- All paths in this file are repo-relative; `PRJ_ROOT` is the checkout-root env var the tooling honors
  (`validate-vault` falls back to the workspace root when unset).
- Gate crate is **`web-topcoat`**, never `topcoat` (that is the CSS framework). Env prefix for tests:
  `APP_CONFIG_HOME=/home/user/.config-fresh TMPDIR=/var/tmp` (host values — see the evidence note above).
- **`check-brand` and `validate-vault` are part of the standard per-commit gate set** — run both every time.
  `check-brand` scans `xtask` sources too: brand tokens (`source-of-truth`, `SOT`, …) are errors in scanned
  surfaces, so fixtures and user-agent strings must be brand-free (lesson from `1e88633`). The vault
  (`notes/`) is a deferred surface — prose there may keep historical brand names.
- Any function containing a `view!` expansion needs `cx` in scope (codegen emits `let cx: &Cx = &cx;` —
  topcoat-view-grammar `view/hir/scope.rs:51`).
- Process: always `-F` for commit messages (shell eats backticks); no `#[allow]` to silence clippy; no
  `cargo fmt --all` (format only files owned end-to-end); never commit on `main`; never delete
  `~/.git-credentials`; squash-merges run through `github pr-merge` (agent-delegated 2026-12-15) — never
  rebase-merge or merge-commit.
- Known fmt baselines (do not chase, do not reformat outside owned files): `engine/src/lib.rs` 77,
  `vault/mod.rs` 37, `error.rs` 30, `xtask/.../validate_skill_bundles/json.rs` 24, `web-topcoat lib.rs` 15,
  `connect.rs` 10, `broker.rs` 10, `pages/mod.rs` 8, `pages/vault.rs` 7, cli `lib.rs` 6 — repo-wide 114/44
  (issue #23 owns the sweep).
- Documented host-env test failures are noise, not regressions: engine bwrap flake (+3 ignored) and xtask
  `tokenizer_uses_pinned_nix_cache`.
- `/docs` splice markers: `</head>`, `<body>`, first `</header>`, last `<footer>`, `</body>` — marker drift
  returns 500 + eprintln from `splice_docs_chrome`.
- The Arena live preview cannot reach the local app: the e2b gateway 502s on hand-built `{port}-{sandbox}`
  hosts, and the private-session gate (exact `Host: 127.0.0.1:4262`, one-use `/_open/` cookie,
  `frame-ancestors 'none'`) assumes direct loopback access anyway. Test the UI via `docker compose up` or
  a local `app --open --headless`; the container-mode entry link prints in the logs as
  "Docker private Source of Truth: <http://127.0.0.1:4262/_open/><token>".
- Older phase handoffs live in the same directory (`phase5-handoff*.md`,
  `rust-cross-platform-migration-handoff.md`); this wrap-up is `notes/internal/docs/shared-topnav-handoff.md`.
