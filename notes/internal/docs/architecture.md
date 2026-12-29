---
id: decision-architecture
type: decision
title: "Architecture Design: Brand-Neutral Configuration, Visibility, and the API Plane"
created: 2026-12-15
modified: 2026-12-15
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [documentation]
---

# Architecture Design: Brand-Neutral Configuration, Visibility, and the API Plane

**Status:** draft for review — 2026-12-15
**Scope:** configuration/branding rules, content model (visibility), the `api` crate, headless tool
access, collaborators, deployment path. Supersedes the ad-hoc notes from the web-adapter discussion;
the web adapter becomes a thin consumer of everything specified here.

> Current brand values (`Source of Truth`, `source-of-truth`, `SOT`) appear in this document only as
> *inventory of what exists today*. They are not targets — the point of §1 is that after this lands,
> a rebrand touches a short checklist and nothing else.

---

## 0. Locked decisions

| # | Decision |
|---|---|
| D1 | **Collaborators are API-plane only.** They never see git, GitHub, or the repo. They see the app. John's repo may stay fully private forever. |
| D2 | **Tailnet first** (running today for own work), **hosted on own domain next** (target: tomorrow). |
| D3 | **Multi-source vaults: future.** Single canonical vault + public projection for v1; leave room in the types. |
| D4 | **Flat vault + strict `visibility` enum, default `private`.** Folders are information architecture, not security. |
| D5 | **Anonymous = public read, read-only.** GitHub-for-the-layman. |
| D6 | **Zero brand literals outside designated files.** Enforced by a check script in CI, not by discipline. |
| D7 | **One `api` top-level crate** consumed by web and CLI (and anything else later). |
| D8 | **Triage, don't bulk-port.** Every `build/` and `tests/` script gets a destination via the §1.8 ladder: **product behavior → the app** (engine/CLI — the default), **verification → Rust tests**, **repo/CI orchestration that can be neither → `xtask`** (last resort, justified per instance), **wrappers → deleted**. Shell survives only as zero-logic launchers (direnv/nix/docker one-liners). |
| D9 | **Documentation has three homes.** Canonical app docs (decisions, schema, architecture, help) live *in the vault* as `internal`-flagged notes and are seeded to new vaults; `documentation/` holds only final public-facing Typst/PDF outputs; flag-built projections serve the world (§2.6). |
| D10 | **`notes/` is the vault, `content/` is the crate.** The data directory renames `content/` → `notes/` (`vault.root = "notes"`); a new top-level `content` crate owns everything that goes into notes — contracts, writing, editing, deleting, curating, cleaning (§2.7); deliberately **not** merged with `configuration` — two layers, import vs use (§2.7). |

---

## 1. Brand-neutral configuration

### 1.1 Principle

> The **root `Cargo.toml` `[workspace.metadata]`** is the single source of truth for anything
> brand-shaped or system-shaped. The **`configuration` crate** is the only code allowed to read it,
> expand it, read the environment, and resolve the final values. **Every other crate consumes
> resolved constants/functions.** User-facing prose (README, docs, notes) is content, not code.

### 1.2 What already exists (extend, don't rebuild)

- `configuration/build.rs` reads `../Cargo.toml` and generates `APP_NAME`, `APP_NAME_LOWER`,
  `ENV_PREFIX`, `SITE_URL`, `DEFAULT_*` ports/paths, `REPOSITORY_URL`, license/copyright lines …
  into `OUT_DIR/metadata.rs`, plus `__generated` / prelude modules.
- `configuration/src/__resolved.rs` already resolves runtime values
  (`server_port()`, `runtime_dir()`, `workspace_root()`, …) with env fallbacks.
- `[workspace.metadata.application]` already carries `name`, `slug`, `env_prefix`.

The spine is right. The problem is **compliance** (§1.5) and a few structural gaps (§1.3–1.4).

### 1.3 Resolution layers (the contract)

Precedence, lowest to highest — all resolved inside `configuration`, nowhere else:

1. **Build-time defaults** — `[workspace.metadata]` → generated constants (already works).
2. **Config file** — `config_path()` (already exists; `{ENV_PREFIX}_CONFIG` override).
3. **Environment** — read *only* through `configuration::env` (§1.4).
4. **Process/CLI flags** — passed by the caller into `configuration` resolve functions
   (e.g. `serve --port`).

Everything downstream takes a resolved value: `&Config` or a generated constant. No crate calls
`std::env::var` directly — enforced by the check script (§1.6).

### 1.4 Rules

**R1 — Brand literals live in exactly three places:**
root `Cargo.toml` (metadata + `[workspace.package]` prose fields), the `check-brand` allowlist
itself, and content/docs prose. Nowhere else.

**R2 — Environment access goes through one helper**, built from `ENV_PREFIX`:

```rust
// configuration crate
pub fn env(key: &str) -> Result<Option<String>, Error> {   // reads "{ENV_PREFIX}_{key}"
  var(format!("{}_{key}", ENV_PREFIX)).optional()
}
// configuration/src/__resolved.rs line 68 today: var("SOT_SERVER_PORT")  →  env("SERVER_PORT")?
// Third-party contract vars (HOST, PORT, NOTEDISCOVERY_*, GITHUB_TOKEN, PRJ_*) are not brand:
// they may stay literal, but are still read via configuration::env::external(...) so the
// inventory of every env var the system reads lives in one crate.
```

**R3 — Metadata strings may use `{slug}` / `{name}` placeholders**, expanded by `build.rs`:

```toml
[workspace.metadata.notes]
state_dir = ".local/state/{slug}/notediscovery"   # today: ".local/state/sot/notediscovery"
```

A rebrand then updates paths without editing them by hand.

**R4 — Derived names are generated constants, not literals:**

| Today (literal) | Becomes (derived) |
|---|---|
| cookie `sot_local` (`local.rs`) | `SESSION_COOKIE = format!("{slug}-local")` |
| MCP ids `source_of_truth` / `source-of-truth` (`connect.rs`) | `MCP_SERVER_TOML_ID` (`slug.replace('-', "_")`), `MCP_SERVER_JSON_ID` (`slug`) |
| `sot-backup/` folder | `BACKUP_DIR_NAME = format!("{slug}-backup")`; adoption recognizes the legacy name as an alias |
| HTML titles / brand marks | `APP_NAME` / `APP_NAME_LOWER` (partially done: `home_content::BRAND` etc.) |
| `"Source of Truth"` in ~72 error/UI strings | brand-free wording, or `APP_NAME` where the brand belongs |
| `Source of Truth.desktop` | generated from metadata (xtask or build step) |

**R5 — Package/crate names are role-based, brand-free.** `sot-engine` → `engine`,
`sot-web-shared` → `web-shared`, `sot-cli` → `cli`, `sot-configuration` → `configuration`,
`sot-macros` → `macros`, `sot-macros-proc` → `macros-proc`, `sot-selectors` → `selectors`.
They are private path dependencies; nothing is published. The **binary name** (`[[bin]] name` in
`interfaces/cli/Cargo.toml`) is the one compile-time identifier that may carry the brand — it goes
on the checklist (§1.7), not scattered.

**R6 — No script logic (D8): everything that survives reads `configuration` in-process.**
App-bound code, tests, and the few justified xtasks all depend on the `configuration` crate and
read `ENV_PREFIX`, `APP_SLUG`, state paths etc. directly — strictly better than shell parsing
TOML (§1.8). Until a shim dies, it sources `build/env.sh` (which parses root `Cargo.toml`) and
restates nothing; `compose.yaml`, `Dockerfile`, `docker/entrypoint.sh` use build-args/env from
the same source — zero brand strings in any of them.

### 1.5 Current violation inventory (the work)

Counts across `interfaces/ controller/ macros/ configuration/ build/ xtask/` (rs+toml):

| Pattern | Hits |
|---|---|
| `sot_` | 476 |
| `sot-` | 271 |
| `SOT_` | 93 (17 distinct env names, e.g. `SOT_STATE_DIR`, `SOT_NOTES_URL`, `SOT_VAULT_STATE_DIR`) |
| `Source of Truth` | 72 |
| `source-of-truth` | 91 |
| `source_of_truth` | 6 |
| Raw `var()`/`var_os()` outside `configuration` | 39 |
| `docker/entrypoint.sh` | 45 |
| `compose.yaml` + `Dockerfile` | 16 |
| Other scripts + docker (`docker/entrypoint.sh` alone: 45) | 99 scripts in `build/` (37) + `tests/` (62) — all in scope for D8, see §1.8 |
| Package names carrying brand | 7 workspace deps + 7 manifests |

Worst offenders: `controller/engine/src/error.rs` (243), `vault/broker.rs` (125),
`vault/service.rs` (36), `vault/setup/git.rs` (31), `vault/connect.rs` (30).

### 1.6 Enforcement: `cargo xtask check-brand`

The checker itself is an xtask (§1.8 rung 3: it gates files cargo doesn't compile — md, nix, sh —
so it can be neither app code nor a `cargo test`). Added to `cargo xtask check` / CI alongside the
existing `check_rules_budget` pattern:

```rust
// xtask/src/bin/check_brand.rs — fails if brand tokens appear outside the allowlist.
const FORBIDDEN: [&str; 6] = ["SOT_", "sot-", "sot_", "Source of Truth", "source-of-truth", "source_of_truth"];
// allowlist: root Cargo.toml (source of truth), the xtask itself, README.md,
//            documentation/ content/ design/ (prose)
// scan: interfaces controller macros configuration build xtask docker compose.yaml *.desktop .envrc flake.nix
```

- **Allowlisted:** root `Cargo.toml` (source of truth), the checker itself, prose (docs/content),
  this design doc.
- **Not allowlisted:** member manifests (they become role-named per R5), all Rust, all other
  scripts (until P0b deletes them), compose, Dockerfile, the `.desktop` file (generated per R4).
- `configuration`'s own test asserting `APP_NAME` must compare against the metadata parsed at test
  time, not a literal — keeps the allowlist at exactly two entries.

This converts D6 from a promise into a red build.

### 1.7 Brand-change checklist (the payoff)

After §1 lands, a rebrand is:

1. Root `Cargo.toml`: `[workspace.metadata.application]` `name` / `slug` / `env_prefix`
   (+ `[workspace.package]` `repository` / `description`). Paths with `{slug}` update themselves.
2. `interfaces/cli/Cargo.toml`: one line, `[[bin]] name`.
3. `cargo build` — `build.rs` regenerates every constant.
4. `cargo xtask check-brand` — catches any straggler.
5. Prose (README/docs/notes) — manual, can lag; it is content.

**Side effects to be aware of** (all handled by existing UI, but real):

- Cookie rename → active browser sessions invalidate once (acceptable).
- MCP id rename → existing client configs show as *conflicts* on the Connect page, which already
  hides snippets and tells the user to rename/remove — exactly the right behavior.
- State-dir rename (if slug is in the path) → one-time migration note in CHANGELOG; recognize the
  old directory as fallback in `configuration` for one release.

### 1.8 Script elimination: triage every script, xtask only as a last resort (D8)

**Principle:** scripts are not "migrated" as a class. Each file is triaged down a ladder; you
stop at the first rung that fits. **xtask is the *last* resort, not the default** — if the
behavior can live in the shipped app, it must.

```text
1. Product behavior (something the app does for users)?
      → engine / CLI subcommand — Rust, in-app.        ← the default destination
2. Verifying the app's behavior?
      → crate integration test (#[ignore] if env-heavy).
3. Repo/CI orchestration cargo alone can't express?
      → xtask — ONLY with a one-line justification in xtask/README.
4. Thin alias for an existing cargo/subcommand?
      → delete it; update the caller.
5. Unavoidable process entry point (direnv, docker)?
      → zero-logic shim (R6).
```

**Why the ladder matters here:** ~11 `build/*.py` files are not tooling at all — they are
**runtime product code the engine shells out to today** (`public-session-{prepare,supervisor,helper}.py`,
`prepare-public-generation.py`, `verify-public-archive.py` — `agent-access.md` still calls the
Python catalog helper "legacy"). Those are rung 1: they move *into the engine* as Rust, and the
app stops depending on Python for its own features. Porting them to xtask would keep the product
dependent on a build directory — exactly what rung 1 (rule 2 below) forbids.

**Current estate (100 files):**

| Tree | `.sh` | `.py` | Other (stays) |
|---|---|---|---|
| `build/` | 26 | 11 | 9 `.nix` (Nix expressions — not scripts), 2 `.json`, 1 `.rs` |
| `tests/` | 23 | 39 | — |

**Triage of the estate (destination per group; decide the file before writing any Rust):**

| Group | Files | Rung | Destination |
|---|---|---|---|
| Engine runtime helpers (Python the engine invokes) | `public-session-{prepare,supervisor,helper}.py`, `prepare-public-generation.py`, `verify-public-archive.py`, `select-rules.py`, `select-skills.py` | 1 | **engine** (`public_session_*`, `public_generation` already exist in Rust — finish them); delete the `.py` when the engine stops spawning them |
| User workflows | `vault-commit.sh`, `validate-vault.sh`, `agent-mirror.sh`, `serve.sh`, `web.sh`, `web-service.sh`, `notediscovery.sh`, `status.sh` | 1 | **CLI subcommands** (`cli vault commit`, `cli vault validate`, `cli mirror prepare`, existing `serve`/`stop` …) — thin orchestrators over `content` contracts + git (§2.7); docs switch to the commands |
| Already ported to xtask | **deleted in P0:** `build/check-rules-budget.sh` (bin now resolves the selected vault via `configuration::select_vault_with_config`), `tests/check-rust-api.sh` (pure `cargo test --bin` alias). **Port incomplete — dies in P0b with its port:** `tests/check-{error-exports,rust-entry-points,rust-public-prelude,rust-path-review,rust-proc-macro}.sh` (real-rustdoc fixture coverage the unit tests don't have), `check-skill-companion-bodies.py` (bin not wired: parity pending), `public-mirror-content-contract.py` (live caller `verify-public-archive.py`), `validate-skill-bundles.py` (bin is a fail-closed stub) | 3→done → **corrected** | verify the port before deleting; each original dies with its port |
| CI/dev orchestration | `check.sh`, `lint.sh`, `test.sh`, `fmt.sh`, `fix.sh`, `clean.sh`, `init.sh`, `commit.sh`, `dev.sh`, `dump.sh`, `print.sh`, `watch.sh`, `mark.sh`, `toolchain.sh` | 3 or 4 | fold into `cargo xtask check|fmt|test` **only where cargo alone can't express it**; pure aliases (`fmt.sh`→`cargo fmt`) are rung 4: **delete**. `toolchain.sh` content already lives in `configuration` (`toolchain.rs`) |
| App-behavior probes → tests | `tests/*-probe.py` (bubblewrap, topology, broker, serving, mcp relay …), `phase5-*`, `owned_launch_*` | 2 | **crate integration tests** (`#[ignore]`-gated; spawn the external tool from Rust). Their `test_*.py` pytest wrappers die with them |
| Test harness shims | `tests/{environment,dev-shell,serve,watch}.sh`, `tests/check-*.sh` (ported) | 4 | **delete** once callers use `cargo test` / `cargo xtask …` |
| Fixtures for third-party Python tools | `tests/prepare-*-fixture.py` (only where the *subject under test is Python*: NoteDiscovery, Basic Memory) | exception | minimal `.py` fixture drivers, allowlisted in `xtask/README` + `check-brand`; default remains Rust |

**Rules:**

1. **Triage before porting.** Every file gets its rung recorded (this table, extended in the
   PR) *before* any Rust is written. No file moves to xtask without a recorded reason it can't
   be rung 1 or 2.
2. **Rung 1 beats everything.** If the shipped app does it, it lives in `engine`/`cli` — never in
   `xtask`, never behind a `build/` path. The app must not depend on the build directory.
3. **Rung 2 tests live in the owning crate's `tests/`**, run by `cargo test`; env-heavy ones are
   `#[ignore]`d and listed in CI explicitly.
4. **Rung 3 xtasks depend on `configuration`** in-process (R6) and carry a one-line
   justification in `xtask/README` ("why this is not app code and not a test").
5. **Rung 4 is the common case for dev wrappers** — most of `build/*.sh` should end up *deleted*,
   not ported. A wrapper that only sequences `cargo fmt && cargo clippy` is not "logic," it's
   duplication; delete it and document the two commands (or one `cargo xtask check` if CI needs
   a single entry point *with* real logic — gates, ordering, env).
6. **`.nix` files are not scripts** — they stay. Any `.sh` invoked by a nix derivation follows
   the same ladder; the derivation then calls the resulting binary/xtask.
7. **Allowed remainder (zero-logic shims, R6):**
   - `build/env.sh` — direnv bootstrap; values come from `cargo xtask print-env` (or a
     generated file), never restated.
   - `docker/entrypoint.sh` — prefer dropping it: `ENTRYPOINT ["<binary>", "serve"]`.
   - `compose.yaml` / `Dockerfile` — build-args only, no brand strings.
   Anything with `if`, loops, parsing, retries, or process supervision is Rust (rung 1/2/3).
8. **Order:** rung-1 engine helpers first (they unblock removing Python from the product),
   then CI-gating entry points (they gate everything), then user-workflow commands, then
   probes/tests, then deletions. Each change deletes its original in the same commit.

**Where it sits in the plan:** **P0** covers the ladder's CI-gating rung (single `cargo xtask
check` entry point + `check-brand`, so the brand gate itself is xtask-not-shell) and the
already-ported deletions; **P0b** is the rest of the estate by rung — starting with the rung-1
engine helpers; see §7.

---

## 2. Content model and visibility

### 2.1 The schema

```rust
// api crate — single definition, used by parser, validator, selectors, HTTP
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Hash, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum Visibility {
  /// Owner only (default — missing field parses as this).
  #[default]
  Private,
  /// App docs + team: collaborators with a session, plus owner.
  Internal,
  /// The world: anonymous read-only.
  Public,
}
```

Frontmatter:

```yaml
---
id: 2026-12-15-example
title: Example
visibility: private   # optional; absent → private; unknown value → validation error + runtime treats as private (fail closed)
---
```

**Flat vault:** any folder, any depth — `memory/`, `projects/acme/`, whatever. The validator stops
enforcing *"top-level directory == visibility"* (today's rule in `schema.md` §Visibility). Existing
entries already carry `visibility` (the old rule guaranteed flag/directory agreement), so migration
is: drop the placement rule, keep everything else. Directories remain as organizational convention
until John reorganizes at leisure.

### 2.2 Two planes (unchanged truth, now explicit)

| Plane | Rule |
|---|---|
| **Git** | Repo access = everything, plaintext. John's private repo may never be shared. Collaborators never receive git access (D1). |
| **API** | Every read/write passes `Principal` → `authz` → `Visibility`. The only plane collaborators touch. |

### 2.3 Projections (what replaces the directory boundary)

The physical isolation that `public/`-mounting gave us is preserved by **derived trees**, built
from the flag — reusing `public_generation.rs` / `public_manifest.rs` / `agent-mirror.sh
--public-only` machinery, switching their selector from *path prefix* to *flag*:

| Projection | Consumer |
|---|---|
| public-only mirror tree | NoteDiscovery mount (still never sees the `notes/` root or private areas) |
| public-only git archive | optional public remote / static site |
| (in-process) filtered results | API search — no tree needed |

One definition of public: **`visibility == Public`**. Not a path.

### 2.4 Validator changes

- **Remove:** placement rule (directory == visibility).
- **Keep:** public may reference private/internal *by id* but never quote or embed it; lifecycle,
  budgets, frontmatter schema.
- **Add:** unknown `visibility` value → error; projection build fails if any `Public` entry fails
  validation (the published set is only as good as the validator).

### 2.5 Replacement text for `documentation/schema.md` §Visibility

```markdown
## Visibility

### Levels

| Level | Meaning and access | Publishing eligibility |
|-------|--------------------|------------------------|
| `private` | Owner only. The default when the field is absent. | Not eligible. |
| `internal` | The app's canonical docs (decisions, schema, architecture, help — §2.6) plus team-shared notes; collaborators signed in to the app, plus the owner. Never public distribution. | Not eligible. |
| `public` | The world: readable by anyone, authenticated or not, read-only. | Eligible, subject to lifecycle. |

Visibility is a strict enum in each entry's frontmatter and is the only source of truth.
Folders are organization, not access: any entry may live in any folder. The validator rejects
unknown values; a value that fails to parse is treated as `private` at runtime (fail closed).

### Two planes

- **Repository access equals full visibility.** Anyone with git access can read every entry at
  every level. Collaborators do not receive repository access; they use the app.
- **The API enforces visibility on every request** using the caller's principal (anonymous,
  session, or token). Anonymous callers can read `public` entries and nothing else, and cannot
  write at any level.
- **Published projections** (the NoteDiscovery mount, any public remote) are derived from the
  flag, never from folder names, and contain only validated `public` entries.
```

### 2.6 Documentation model (D9)

Three homes, one rule — **canonical markdown lives in the vault**:

| Home | Holds | Audience |
|---|---|---|
| **Vault, `visibility: internal`** (§2.1) | The app's own documentation: decisions, schema, architecture, design notes, handoffs, help — "everything related to the app" | Owner + collaborators read it; canonical, versioned with everything else |
| **`documentation/`** | *Only* final public-facing outputs: Typst sources → PDFs (presentations, guides) | Published |
| **Flag-built projection** (§2.3) | Public entries as a tree/remote | Anonymous read |

Migration of today's `documentation/*.md`:

- **Canonical → vault (`visibility: internal`):** `schema.md`, design/decision docs, handoffs,
  baselines — each gains standard frontmatter (`id`, `visibility: internal`, `lifecycle: active`).
  Kept under an `internal/` folder as *organization only* — access is the flag, not the path (D4).
  In-repo references (README links, xtask readers) update in the same change.
- **Outputs → stay `documentation/`:** presentation material and anything Typst-rendered;
  `documentation/` stops being a canonical store.
- Internal notes never enter the public projection (flag), so app docs can't leak.
- In this repo the vault *is* the app's documentation store — our own docs must satisfy the
  contracts they define (frontmatter and all). That is the dogfooding the product claims.

Seeding: setup already seeds `public` rules/skills; it also seeds a curated **internal help
subset** (how the app works, schema basics) so every vault can answer questions about itself.
The project's full development history stays in *this* vault — a new user's vault gets the help
subset, not our handoffs.

### 2.7 The `content` crate (D10)

A new top-level workspace member — the domain layer for everything that goes into `notes/`:

| Crate | Owns |
|---|---|
| `configuration` | *Where* the vault is — paths, config resolution (stays: `configuration/src/vault.rs`) |
| **`content`** | *What's in it* — **contracts** (frontmatter/reference/budget validation; the Python validator becomes Rust here), **writing, editing, deleting, curating** (lifecycle: draft/active/superseded), **cleaning** (orphans, normalization), **projections** (flag-built public trees) |
| `api` | *Who may do it* — `Store`, `Principal`, `authz`, HTTP (§3) |
| `engine` | Orchestration — index/search sessions, broker, NoteDiscovery, process supervision; *calls* `content` |
| `web` / `cli` | Surfaces over `api` |

**Boundary test:** reads env / config files / CLI overrides → `configuration`; reads or writes
markdown, vault, or git → `content`; decides who may → `api`; orchestrates processes/indexes →
`engine`. Direction is one-way: `content` → `configuration`, never back.

**Import vs use — two layers, deliberately not merged (deliberated 2026-12-15).** `configuration`
is the *import* layer: inputs (env, config files, workspace metadata, CLI overrides passed in by
the edge parsers) → one validated, resolved `Settings`; fail-fast, read once, **no domain logic**
— it never touches markdown, git, or the vault tree. The vault's *choice* and *root path* are
settings and stay there; vault *behavior* never enters. `content` is the *use* layer: it receives
`Settings` (paths, budgets) and owns the data lifecycle — the vault utilities are the biggest
consumer of shared data, not a section of it. A merge would invert this (config never needs
content) and drag git/rumdl/markdown into every consumer that only wants an env var, while mixing
two rhythms — fail-fast input validation vs continuous CRUD — in one crate; a single
`content/{app,web,notes}` crate is the merge in disguise (`app` = config inside the domain
crate). Site info: a setting → `configuration`; managed data → `content` (possibly stored as
notes themselves).

Extraction is gradual: working-tree CRUD (`engine/vault/working.rs`) and validation move into
`content` first (P1–P2); search/index/session machinery stays in `engine`. `cli vault commit` /
`cli vault validate` (§1.8 rung 1) become thin orchestrators over `content` contracts + git.

---

## 3. The `api` crate

### 3.1 Placement

```text
api/                      # new top-level workspace member
  Cargo.toml              # name = "api"  (role name, R5)
  src/
    lib.rs
    visibility.rs         # Visibility enum (§2.1)
    entry.rs              # Entry, EntryId, Draft, Revision, Hit
    principal.rs          # Principal, Scopes, Role
    authz.rs              # the one place access is decided
    store.rs              # trait Store (dyn-safe, VaultFuture pattern)
    guarded.rs            # Guarded<S> decorator enforcing authz
    error.rs              # stable API error codes
    http.rs               # feature "http":  axum Router  /api/v1/…
    client.rs             # feature "client": reqwest Store impl (workspace already depends on reqwest)
```

- **`engine` implements `Store`** (the current `VaultService` logic, ungated core).
- **`web` and `cli` consume `Guarded<dyn Store>`** — never the raw store.
- Features: `http`, `client` — web enables `http`, CLI enables `client` (+`http` for `serve`).

### 3.2 Core types

```rust
pub type VaultFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;  // moved here from web-shared

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Principal {
  pub actor: Actor,            // Anonymous | Session(id) | Token(id) | Owner
  pub scopes: Scopes,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Scopes {
  pub read: BTreeSet<Visibility>,
  pub write: BTreeSet<Visibility>,
  pub admin: bool,             // refresh index, manage tokens/invites
}

impl Scopes {
  pub fn owner() -> Self { /* read+write all, admin */ }
  pub fn anonymous() -> Self { /* read {Public} */ }
  pub fn can_read(&self, v: Visibility) -> bool { self.read.contains(&v) }
  pub fn can_write(&self, v: Visibility) -> bool { self.write.contains(&v) }
}
```

**Default grants** (fail closed — D4/D5):

| Principal | read | write | admin |
|---|---|---|---|
| Anonymous | `public` | — | no |
| Session — collaborator `viewer` | `public`, `internal` | — | no |
| Session — collaborator `editor` | `public`, `internal` | `internal` | no |
| Session — owner (local bootstrap, or hosted owner login) | all | all | yes |
| Token — **default** | `public` | — | no |
| Token — granted (`--scope`) | as scoped | as scoped | if scoped |
| John's AI tools | typically `owner`-grade or `read+write private` — his choice per tool | | |

Consequences worth stating: **`public` writes are owner-only by default** (public is read-only per
D5, for collaborators *and* for tokens unless explicitly granted `write:public`); **`private` never
appears for collaborators** in v1 (per-entry/per-visibility grants = phase 2, §6).

### 3.3 Authz — one function, one place

```rust
// authz.rs — every entry point calls this; nothing else decides
pub fn gate(principal: &Principal, action: Action, target: Visibility) -> Result<(), Error> {
  match action {
    Action::Read if principal.scopes.can_read(target) => Ok(()),
    Action::Write if principal.scopes.can_write(target) => Ok(()),
    Action::Admin if principal.scopes.admin => Ok(()),
    // Anonymous is not told the entry exists (GitHub behavior); authenticated callers get a clear 403.
    _ if principal.is_anonymous() => Err(Error::NotFound),
    _ => Err(Error::Forbidden),
  }
}

pub fn gate_visibility_change(p: &Principal, from: Visibility, to: Visibility) -> Result<(), Error> {
  // Any change touching `public` needs write:public (old or new) → owner-only by default.
  gate(p, Action::Write, from)?; gate(p, Action::Write, to)
}
```

```rust
// guarded.rs — the decorator web/CLI actually hold
pub struct Guarded<S: Store + ?Sized> { inner: Arc<S> }
impl Store for Guarded<S> {
  fn search(&self, p: &Principal, q: Query) -> VaultFuture<'_, Result<Vec<Hit>, Error>> {
    // gate nothing up front (a query is allowed for any principal), then POST-FILTER results:
    // snippets leak content — every hit passes can_read before it is returned.
  }
  fn read(&self, p: &Principal, id: EntryId) -> … { /* gate after loading visibility */ }
  fn save(&self, p: &Principal, draft: Draft) -> … { /* gate Write(draft.visibility) */ }
  fn set_visibility(&self, p: &Principal, id: EntryId, to: Visibility, rev: Revision) -> … {
    /* gate_visibility_change + existing revision conflict (409) */
  }
}
```

Rules this encodes:

- **Search filters, never truncates by role-blind index** — the `PublicVaultSearch` idea from the
  web discussion collapses into `Guarded` + `Principal::Anonymous`.
- **Read of an unreadable entry → 404** (no existence leak) for anonymous; **403** for
  authenticated-but-unscoped.
- **Visibility change requires write on both sides** → editors cannot publish or unpublish.
- **Index refresh / setup / connect actions → `Admin`.**

### 3.4 HTTP surface (`http.rs`, feature `http`)

All routes under `/api/v1`, JSON, `Authorization: Bearer <token>` or session cookie
(both resolve to `Principal` — same gate either way):

| Route | Auth | Notes |
|---|---|---|
| `GET /whoami` | any | echoes principal + scopes (anonymous included) |
| `GET /search?q=&limit=&source=` | any | results post-filtered by `can_read` |
| `GET /entries/{id}` | any | 404/403 per §3.3 |
| `POST /entries` | `write(v)` | create; revision conflicts → 409 |
| `PUT /entries/{id}` | `write(v)` | body/title update, `If-Match: <revision>` |
| `PATCH /entries/{id}/visibility` | write both | promote/demote |
| `DELETE /entries/{id}` | `write(v)` on the entry's visibility | remove the entry; git history is the undo (§3.7) |
| `POST /admin/refresh` | admin | index refresh |
| `GET /status` | any | index phase, source commit |
| `GET /notes/*` | session or anonymous | **reverse proxy** to NoteDiscovery (loopback/UDS), method-filtered read-only for anonymous — from the earlier web-adapter decision |

`source: Option<String>` on query/entry types from day one (single value today = canonical vault)
so D3 doesn't break the API later.

Error body: `{ "error": { "code": "forbidden", "message": "…" } }` with stable `code`s; miette stays
for CLI rendering, JSON for HTTP.

### 3.5 What the web adapter becomes

- `local_router` (owner session) → `Guarded` with owner principal — unchanged UX.
- `dynamic_router` (public) → `Guarded` with `Principal::Anonymous`, plus collaborator session
  middleware when a session cookie is present (hosted phase).
- Pages call `Store`; they never touch the engine or env directly. The vault pages, search page,
  and notes proxy are all consumers of §3.

### 3.6 Concurrent edits and save-time reconciliation (O3)

Today `working.rs` hashes content into an opaque `revision` and save is strict compare-and-swap:
mismatch → 409 (covered by a test). That already prevents lost writes; v1 upgrades it to
*reconcile* instead of *refuse*:

- **Save carries `If-Match: <revision>` plus the `base`** (the content the editor loaded)
  alongside the new `body`.
- **Fast path:** current hash == `If-Match` → write, return new revision (unchanged behavior).
- **Diverged → three-way merge `diff3(base, current, body)`:**
  - **Non-overlapping edits auto-merge**, write the merged content, respond
    `200 { merged: true, revision }`. Two people editing different sections of one note both
    land — "allow simultaneous changes" for the common case.
  - **Overlapping edits → structured 409** carrying `current`, `current_revision`, and the
    submitted text (never dropped — the editor already preserves it) for a side-by-side.
- **No `base` → strict CAS** (today's behavior) — the default for API/AI clients: get 409,
  re-read, reconcile. Same `REVISION_CONFLICT` pattern the `bm_edit` trials recorded.
- **Live updates:** the open entry polls its revision (`If-None-Match` → cheap `304`) and shows
  "changed elsewhere" when it moves; saves are already visible to search immediately via the
  working-copy overlay (`overlay_paths`), no index refresh needed. SSE can replace polling later.
  **Real-time co-editing (CRDT/OT) stays out of scope** — consistent with deferring collaboration
  frequency to ROADMAP Phase 16.

### 3.7 Delete in v1 (O4 — reversed: it ships)

Delete is create's twin: remove the file, the overlay drops it from search, the projection
rebuild drops it from public, git history is the undo. The earlier "no delete in v1" call is
reversed. Rules:

- `DELETE /entries/{id}` requires **`write` on the entry's current visibility** (public entries:
  owner-only, consistent with §3.2) — an editor can delete `internal`, not `public`.
- No soft-delete state in v1; `lifecycle` stays a curation tool (draft/active/superseded) and git
  is the recovery path.
- **Dangling references:** entries referencing a deleted id become a *validator warning*, not an
  error — publishing must not fail because someone cleaned up first.
- Implemented once as `content::delete` (§2.7); API route and CLI share it.

---

## 4. Headless tool connection (no browser)

### 4.1 Tokens

```bash
cli token create --name vscode --scope read:public,read:internal,write:internal
# → prints once: <opaque>; stored hashed with id, name, scopes, created, last_used
cli token list
cli token revoke <id>
```

- Minting requires an **owner** principal (local owner session on loopback, or owner login hosted).
- Tokens are the *only* credential tools carry. Scope grammar: `read|write` × `public|internal|private`,
  plus `admin`. Default when `--scope` omitted: `read:public` (fail closed).

### 4.2 MCP / stdio tools

```bash
cli mcp install codex        # writes config; command = stable stdio launcher
cli mcp install vscode
cli mcp verify codex
```

- The Connect **page** already renders these snippets; it becomes a read-only view of
  `cli mcp install --print` — one implementation, two surfaces (no repetition).
- **The stdio launcher receives the token via env** (`{ENV_PREFIX}_TOKEN`, injected by the
  installer) and presents it on **every** broker/socket request. The local Unix socket therefore
  stops being owner-equivalent: same `Principal` → same `gate`. Local and remote tools have one
  auth story.

### 4.3 Plain HTTP tools / scripts

```bash
export {ENV_PREFIX}_TOKEN=…
curl -H "Authorization: Bearer $TOKEN" https://host/api/v1/search?q=…
```

This is the `gh`-without-a-browser path you asked about: VS Code, curl, homegrown scripts — all
the same tokens, all revocable from `token list`.

---

## 5. Collaborators (Notion-like, API-plane only — D1)

### 5.1 Roles → scopes (v1)

| Role | read | write | admin | Sees John's `private`? |
|---|---|---|---|---|
| `viewer` | `public`, `internal` | — | no | no |
| `editor` | `public`, `internal` | `internal` | no | no |
| `owner` | all | all | yes | yes |

`internal` carries the app's canonical documentation (§2.6) *and* team-shared notes; collaborators
read it (agreed O1). `private` is owner-only in v1; per-entry shares come later without API breaks
(new route, same types).

### 5.2 Invite flow (works with no email, no password infra)

```bash
cli invite create --role editor --expires 7d
# → https://host/invite/<one-time-token>   John sends it however he likes (Signal, email, …)
```

1. Collaborator opens the link → redeem → **session cookie** (same cookie machinery as §1.4,
   different principal) → lands in the app.
2. Optional: set a password on first redemption so the link can expire; v1 can skip passwords
   entirely (link *is* the credential, single-use, time-limited).
3. `cli invite list / revoke` — revoking kills sessions bound to that invite.

Browser humans get sessions; their tools get tokens minted *under their role* — both flow through
`Principal` → `gate`. One authz path for every client.

### 5.3 What collaborators experience

They open the app (tailnet URL or hosted domain), search, read `public` + `internal`, editors save
`internal` notes, their AI tools use their tokens. They never see git, never see a repo URL, never
see `private`. John's GitHub is irrelevant to them — **they see the app** (your sentence, made
literal in the schema).

### 5.4 Sync model when hosted (recommendation, see O3)

Canonical vault lives **on the server**; John's machines sync via git with *his* credentials
(`.vault-commit` automation already exists). Collaborators touch only the API plane. Tailnet phase
inverts nothing: same app, same principals, just a loopback/tailnet bind (§6).

---

## 6. Deployment path

### Phase 0 — today (own work, tailnet) ✅ running

- App binds loopback; `tailscale serve` publishes it (already in `app.rs`).
- Owner = local bootstrap session (existing `local.rs` machinery, cookie renamed per R4).
- Everything in §1 (brand) and §2–§4 can be built and tested in this phase — no public exposure.

### Phase 1 — tomorrow (hosted on own domain)

Checklist, in order:

1. **Bind/reverse-proxy:** app stays on loopback; nginx/Caddy on the domain terminates TLS and
   proxies (`/`, `/api/v1`, `/notes/*`). (Alternative: configurable bind host — but loopback +
   proxy preserves today's `authorize` host checks with the least change.)
2. **Auth on the public router** (it has *none* today, by design): session middleware for
   collaborator/owner cookies + bearer for `/api/v1`, anonymous falls through as
   `Principal::Anonymous` (public read only). This is ROADMAP's *"authentication on every
   non-loopback endpoint"* — with the deliberate D5 carve-out for anonymous public **read**.
3. **Rate limit** anonymous reads (per-IP token bucket; limit from config file/env, resolved by
   `configuration`).
4. **Notes proxy** (`GET/… /notes/*` → loopback NoteDiscovery, UDS preferred) so the iframe is
   same-origin and session-gated; anonymous = read-only method filter.
5. **Projections:** NoteDiscovery mount switches to the flag-built public tree (§2.3).
6. **Backups:** vault is now on a server — git remote push + scheduled backup (existing commit
   helper + cron).
7. ROADMAP 425 (TLS/reverse-proxy guidance) gets written from steps 1–4.

### Phase 2 — after

Per-entry/per-visibility collaborator grants (Notion page-sharing granularity), passwords/email
for invites, multi-source vaults (D3), audit trail of who read/wrote what.

---

## 7. Build order (phasing)

| # | Work | Depends | Notes |
|---|---|---|---|
| P0 | §1: `configuration::env`, `{slug}` placeholders, package renames, script/compose cleanup **+ single `cargo xtask check` entry point + `check-brand` (§1.8 rung 3)** + delete the already-ported script twins **+ O6 rename: `git mv content notes`, `vault.root = "notes"`, update every `content/` path reference (metadata, .gitignore, compose, Dockerfile, docs, tests)** | — | mechanical; do first so everything after is written against it; `DEFAULT_VAULT_ROOT` regenerates from metadata — the build.rs design pays for itself |
| P0b | §1.8 ladder over the remaining ~90 files: **rung 1 first** (engine stops spawning Python helpers; workflow scripts → CLI subcommands), then probes → `cargo test`, then deletions of thin wrappers; each original dies with its port | P0 | may trail in parallel with P1–P3; hard rule: **no new `.sh`/`.py` after P0**, and no new file lands in `xtask` without its rung justification |
| P1 | §2: `Visibility` in `api`, validator rule swap, projection selector → flag, `schema.md` rewrite **+ stand up the `content` crate with contracts (Python validator → Rust, §2.7) + doc migration: canonical `documentation/*.md` → vault internal notes, seed the internal help subset (§2.6)** | P0 | schema change while pre-1.0 = cheap now, expensive later |
| P2 | §3: `api` crate — types, `Store`, `Guarded`, `http`; engine implements; web migrates off `sot-web-shared` types **+ `DELETE` route (§3.7) and `diff3` save reconciliation (§3.6); working-tree CRUD moves into `content`** | P1 | biggest chunk; web pages keep working throughout |
| P3 | §4: tokens, `token`/`mcp` CLI commands, stdio launcher carries token | P2 | unblocks *your* daily AI-tool workflow first |
| P4 | §6 Phase 1: public-router auth, sessions, invites (§5), rate limit, notes proxy, TLS proxy | P2–P3 | unblocks hosted + collaborators |
| P5 | Projections wired for hosted NoteDiscovery + optional public remote | P1, P4 | |

**Status 2026-12-15:** P0–P3 milestone work is merged to `main` through squash #18 (per-phase PRs and evidence
in `p1-progress.md`; P0b rides alongside per its row). Cross-cutting UI chrome = issue #19, **PR #20 open** on
`ui/shared-topnav` (4 commits, gates green, includes the `/docs` header/footer splice; `/presentation` deferred
→ issue #21). **P4 is next**, then P5. Repo follow-ups filed: #22 (`check-rust-api` red), #23 (format sweep).

**ASAP-for-own-work path:** P0 → P1 → P2 → P3 gives you headless, scoped, brand-clean access for
all your tools on the tailnet instance. P4 is the "hosting tomorrow" work. P0b rides alongside —
the only hard rule is **no new shell/Python scripts after P0**.

---

## 8. Decisions (agreed 2026-12-15; O1/O4 refined and O6 added same day)

- **O1 — `internal` = the app's canonical documentation.** Decisions, schema, architecture, help —
  stored as vault notes flagged `internal` and seeded to new vaults; collaborators read the band,
  so it doubles as the team band. `documentation/` becomes Typst/PDF outputs only; canonical
  markdown moves into the vault (§2.6). The new `content` crate owns everything that goes into
  notes — contracts, writing, editing, deleting, curating, cleaning (§2.7). `schema.md` wording
  updates accordingly.
- **O2 — renames in P0.** `[[bin]] name` and `sot-backup` → `{slug}-backup` happen at P0;
  adoption recognizes the legacy `sot-backup` name as an alias (R4).
- **O3 — hosted canonical, with save-time reconciliation.** Once hosted, the server holds the
  canonical vault; John's machines sync via git with his credentials (§5.4). Simultaneous edits:
  `If-Match` + `base` → diff3 auto-merge on non-overlapping changes, structured 409 on overlap,
  strict CAS when no base is sent; live updates via revision polling; CRDT real-time stays
  deferred (§3.6).
- **O4 — delete ships in v1 (reversed from "defer").** It is create's twin: `write`-scoped
  `DELETE`, git history as undo, dangling references = validator warning (§3.7).
- **O5 — invite links only in v1.** Single-use, time-limited link *is* the credential; passwords
  and email come later (§5.2).
- **O6 — `notes/` is the vault.** `git mv content notes` + `vault.root = "notes"` in P0; the
  freed `content/` path hosts the new domain crate (D10, §2.7).
- **D8 — script triage (added, refined 2026-12-15).** All 100 `build/` + `tests/` scripts are
  triaged down the §1.8 ladder — **app first** (rung 1: engine/CLI), tests second (rung 2),
  `xtask` only with a recorded justification (rung 3), thin wrappers deleted (rung 4);
  zero-logic shims for direnv/docker; Python fixture drivers only for third-party Python
  subjects, allowlisted. No new `.sh`/`.py` after P0.
