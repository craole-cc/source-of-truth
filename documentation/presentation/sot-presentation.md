---
marp: true
theme: default
paginate: true
size: 16:9
header: "Source of Truth — Developer Guide"
footer: "sot · craole-cc/source-of-truth"
style: |
  section { font-size: 21px; }
  h1 { color: #1a1a2e; }
  h2 { color: #16213e; border-bottom: 3px solid #0f3460; padding-bottom: 8px; }
  code { font-size: 0.82em; }
  table { font-size: 0.8em; }
  .small { font-size: 0.72em; }
---

# Source of Truth (SOT)

## A Git-backed shared memory for humans and AI agents

_Growing into a durable home for rules, skills, tasks, and sessions — run on your own server, read by every agent in the
same way, curated by you._

---

## 1. What it is, and what problem it solves

- Agents each have **amnesia between runs** and **no shared rules**. The same mistake gets corrected by hand, every
  time, in every agent.
- SOT puts **durable memory + standing rules + on-demand skills** in one place every agent (and human) reads
  identically.
- **Canonical store:** plain Markdown files with YAML frontmatter under `library/` (the _vault_). Git is the audit log
  and the undo.
- Everything else — search index, web UI, agent connection — is **derived** from those files and can be rebuilt or
  replaced.
- **Visibility is the boundary:** `{public,internal,private}/`. Whatever is in `public/` is safe to share. A public
  entry may _point to_ a private one, never contain it.
- **Humans stay in control:** agents propose changes; they do not rewrite the vault directly.
- **No secrets in the vault.** A skill may _name_ secret identifiers (e.g. env var names); values never live in entries.

_Principles: `README.md` · `ROADMAP.md` · `documentation/schema.md`._

---

## Concepts at a glance

| Concern | Holds | Shape | Status today |
| --- | --- | --- | --- |
| **Memory** | Facts, decisions, procedures, projects, people, preferences | Markdown in Git, curated | ✅ Built |
| **Rules** | Standing constraints scoped by language/path/task/project | Markdown in Git | ✅ Built (Phase 5) |
| **Skills** | Things an agent does when relevant (e.g. check email) | Markdown in Git | ✅ Built; bundle delivery in progress |
| **Tasks** | Units of work; checkpoint per step | Durable queue (outside vault) | 🔲 Planned (Phases 7, 9, 10) |
| **Sessions** | One agent's run: prompts, tool calls, results | Append-only event log | 🔲 Planned (Phase 9) |

**The distinctions that matter:**

- A **rule** is always in force for its scope; a **skill** is fetched on demand.
- A **task** owns its checkpoints; a **session** is the transcript of who ran what.
- A **project** is just a vault entry; tasks point to it by slug.

_Detail: `ROADMAP.md` §Decisions._

---

## 2. Getting started — the dev shell

```sh
git clone https://github.com/craole-cc/source-of-truth.git
cd source-of-truth
direnv allow          # or: nix develop
.help                 # lists shortcuts, selected toolchain, commands
```

- **Nix flakes + direnv** load the pinned environment: Rust (pinned nightly + components), Python 3.12 with
  `ruamel.yaml` + `tiktoken` (for vault/rule validation), `treefmt` (+ `rumdl`, `biome`, `alejandra`, `shfmt`,
  `shellcheck`, `tombi`).
- Rust version/components **and** app metadata (app name, server host/ports, vault defaults, runtime dirs) live in
  **`[workspace.metadata]` in `Cargo.toml`**. `configuration/build.rs` reads it and generates constants. Bump toolchain
  → update `Cargo.toml` metadata **and** `flake.lock` together.
- Direnv generates the dotted shortcuts (`.web`, `.check`, `.vault-commit`, …) from `build/env.sh`.
  `build/toolchain.sh describe|check` shows/verifies the selected compiler.

_Refs: `flake.nix` · `Cargo.toml` · `configuration/build.rs` · `build/env.sh` · `build/toolchain.sh`._

---

## 3. Running the app

| Command | What it does |
| --- | --- |
| `.web` / `sot-web` | Start or restart local app; opens browser only on first use |
| `.web --browser` | Deliberately open another tab |
| `.web --headless` | Serve the public app without opening a browser |
| `.web --stop` | Stop the app |
| `.web --service enable\|status\|disable` | Optional systemd **user** unit: start Vault Search quietly at desktop sign-in (`--json` supported) |
| `.watch`, `.dev` | Restart app when source files change (`.watch --headless` for public app) |
| `.run` | Run the app (`--watch` enables watching) |

- Serves at `http://127.0.0.1:4261` by default; if busy, launcher picks next free port and prints the URL. Set `PORT` to
  require a specific one.
- By default the unified app **also starts NoteDiscovery** for the public Notes link and stops it when the web server
  stops. An existing NoteDiscovery instance is left running.
- Linux file-manager launch: open `Source of Truth.desktop`.
- Startup prepares a **snapshot of the committed vault** in the background (see §7).

_Refs: `build/web.sh` · `build/web-service.sh` · `controller/src/app.rs` · `interfaces/web/topcoat/`._

---

## 4. The vault: layout & the entry schema

```text
library/                      ← CANONICAL, Git-tracked (SOT_VAULT_ROOT overrides)
├── public/                   ← safe to publish; NoteDiscovery mounts ONLY this
│   ├── memory/{decisions,facts,people,preferences,procedures,projects}/
│   ├── rules/{common,rust,nix,shell}/
│   ├── skills/
│   └── _templates/
├── internal/                 # same shape — repo users & agents only
└── private/                  # same shape — never exposed to shared interfaces
```

**Visibility-first, then area.** Visibility is the security boundary; type is a convention. The validator enforces:
first path component under the vault == the entry's `visibility` field.

_Refs: `documentation/schema.md` · `ROADMAP.md` §Target Vault Layout._

---

## 4 (cont.) — Entry types & required frontmatter

| Type | Meaning | Typical dir |
| --- | --- | --- |
| `fact` | Recorded assertion about the world | `<vis>/memory/facts/` |
| `preference` | Recorded choice / preferred way of working | `<vis>/memory/preferences/` |
| `decision` | Choice made, with context & rationale | `<vis>/memory/decisions/` |
| `project` | Body of work tracked as a project | `<vis>/memory/projects/` |
| `person` | Record about a person | `<vis>/memory/people/` |
| `procedure` | Steps for carrying out a task | `<vis>/memory/procedures/` |
| `rule` | Standing constraint for a defined scope | `<vis>/rules/<scope>/` |
| `skill` | Reusable instructions for an agent capability | `<vis>/skills/` |

**Every entry:** `id` (stable `type-slug`, unique vault-wide), `type`, `title`, `created`, `modified`, `author`,
`source_tool` (one of `cursor|claude-code|codex|hermes|pi|manual`), `visibility`, `lifecycle`
(`draft|active|superseded|expired`), `tags`. Optional: `supersedes[]`, `superseded_by`, `expires`, `confidence` (0–1),
`published[]` (target, url, RFC3339 `published_at`, 40-char Git `source_version`).

**Naming:** `YYYY-MM-DD-slug.md` for dated entries; `slug.md` for stable ones (people, procedures, projects). Filesystem
dirs are the namespace.

_Refs: `documentation/schema.md` · `build/validate-vault.sh`._

---

## 5. Creating / editing content, validating, committing

**Author an entry:**

- Copy a template from `library/public/_templates/`, fill the frontmatter (validator enforces the schema), write
  Markdown body.
- Or use **NoteDiscovery** (public UI): New from Template → name becomes title+filename; SOT patch defaults destination
  to `memory/` when no folder selected. Avoid `:`/`"` in titles (upstream substitutes name without YAML escaping). Move
  root-level notes into `memory/` before validation; update `modified` when editing by hand.

**Validate:**

```sh
build/validate-vault.sh                 # config/SOT_VAULT_ROOT precedence
build/validate-vault.sh --config FILE   # explicit config
build/validate-vault.sh --vault-root PATH
```

Prints `vault: N entries valid`. Checks placement == visibility, required fields, values,
**no symlinks under `public/`**, skill-bundle sidecars (≤512 files, ≤16 MiB, depth/path limits), and resolved-companion
disclosure rules. Python 3 + adjacent `build/check-skill-companion-bodies.py` + `build/validate-skill-bundles.py` must
travel together.

---

## 5 (cont.) — Committing your changes

**Commit:**

```sh
build/vault-commit.sh --dry-run   # preview: what rumdl would reformat
build/vault-commit.sh             # validate → format changed notes → bump modified → validate → commit only those notes
```

Dry run lists notes rumdl would reformat; helper stops if rumdl would change non-whitespace/table-alignment content.
Excludes templates, ignored, non-Markdown, deletions (use `--include-moves` for renames/untracked public notes).
NoteDiscovery never commits itself.

_Refs: `build/validate-vault.sh` · `build/vault-commit.sh` · `documentation/notediscovery.md` §Templates and Git
history._

---

## 6. Architecture — who owns what, and which way data flows

```text
                         ┌─────────────────────────────────────────────┐
                         │  CANONICAL (authoritative)                  │
                         │  library/  Markdown+frontmatter, Git-tracked│
                         └──────┬───────────────┬──────────────────┬───┘
            vault-commit.sh   │               │ NoteDiscovery      │
            validate+commit   │               │ mounts public/ ONLY│
                              ▼               ▼                    ▼
                    ┌──────────────┐  ┌────────────────┐  ┌──────────────────┐
                    │ Git repo     │  │ NoteDiscovery  │  │ App: Topcoat web │
                    │ history/audit│  │ public UI only │  │ landing + search │
                    └──────┬───────┘  └────────────────┘  └────────┬─────────┘
                           │ HEAD commit                           │ Vault Search
                           ▼                                       ▼
                    ┌─────────────────────────────────────────────────────┐
                    │ DERIVED (rebuildable, read-only)                    │
                    │  snapshot = git archive(HEAD) → mirror prep          │
                    │  (permalinks added) → read-only → Basic Memory index │
                    │  + pristine source/library/ for exact reads          │
                    └──────────────────────┬──────────────────────────────┘
                                           │ MCP over stdio (Bubblewrap-sandboxed)
                                           ▼
                    ┌─────────────────────────────────────────────────────┐
                    │ Broker (owner-only Unix socket, Python launcher)    │
                    │ bm_search · bm_read · sot_rules_select ·            │
                    │ sot_skills_select · sot_owner_skills_select ·       │
                    │ sot_owner_skill_bundles_select · SEP-2640 skills/*  │
                    └──────────────────────┬──────────────────────────────┘
                                           │ stable path, survives refresh
                                           ▼
                    ┌─────────────────────────────────────────────────────┐
                    │ Agent clients: Codex · Pi · Hermes · VS Code        │
                    │ (connect only if authorised for ALL visibility)     │
                    └─────────────────────────────────────────────────────┘
```

**Authoritative vs derived is the whole design:** files in `library/` are truth; Git is history; mirrors/indexes are
caches you can delete.

_Refs: `controller/src/vault/` (`service.rs`, `snapshot.rs`, `mcp.rs`, `broker.rs`, `connect.rs`) ·
`build/agent-mirror.sh`._

---

## 7. Lifecycle of a search / agent request

1. **Snapshot preparation (background, at app start / Refresh index):**
   - `build/agent-mirror.sh` exports `library/` from the current **Git HEAD** into a private state dir
     (`$XDG_STATE_HOME/sot/vault/<checkout-id>/` or `SOT_VAULT_STATE_DIR`). Records `snapshot.commit`.
   - Basic Memory runs **writable** on a prep copy to add canonical permalinks, then a second config indexes that
     prepared copy **read-only** into a separate serving database. A pristine `source/library/` copy (2nd archive of
     same commit) stays separate for exact-source reads.
   - Serving launcher `serve-mcp.sh` runs Basic Memory under **Bubblewrap**: hides the checkout, mounts mirror
     read-only, disables networking; DB/config/home/cache all live **outside** the mirror.
2. **Search (browser Vault Search):** reuses **one sandboxed MCP session** for the active index; also includes
   new/modified working-copy Markdown (agent notes available pre-commit). Entry views/edits read the
   **current working file**; Save preserves frontmatter and reports conflicts if file changed underneath.
3. **Agent request:** client → stable launcher (Python 3, owner-only Unix socket under `/tmp` derived from state dir) →
   **broker** → active Basic Memory session (or pristine source for exact reads).
4. **Refresh:** pointer `current-launcher` switches **atomically before** the Basic Memory session is replaced, so
   existing client processes keep working through the same launcher path with the new snapshot — no client restart
   needed. App restart → broker restarts, clients reconnect via same path.

_Refs: `controller/src/vault/service.rs` (`prepare_snapshot`, `install_snapshot`) · `build/agent-mirror.sh` ·
`documentation/agent-access.md`._

---

## 7 (cont.) — Exact-source reads & snapshot pinning

- `bm_read` normally returns Basic Memory's (possibly normalised) response.
- **`bm_read exact_source=true`** + identifier path (from `bm_search` or a selector) + **`expected_snapshot_commit`**
  returns the **original UTF-8 bytes** from the archived snapshot: frontmatter formatting and line endings preserved.
  Response carries `snapshot_commit` + `source_sha256`. Limited to Markdown under `*/rules/` or skill paths returned by
  the matching selector; rejects symlinks; ≤2,000,000 bytes.
- **Why pin?** Byte-identical source is required for prompt-cache reuse. The pin fails the read if refresh changed the
  snapshot, so the client re-selects. `bm_search` itself returns **no** snapshot commit; non-exact reads/search results
  are unpinned and may span refreshes.
- **Honesty note:** the commit identifies the Git version but does **not** make the archived tree immutable against
  another process running as the same user. Skill resource reads rebuild the manifest from the active tree; the client
  must verify each resource against the digest in its previously received manifest.

_Refs: `controller/src/vault/broker.rs` · `documentation/agent-access.md` §Vault Search in the App._

---

## 8. How Basic Memory & NoteDiscovery were brought in

### Basic Memory (agent read index) — `flake.nix`

- **Source:** pinned GitHub commit `basicmachines-co/basic-memory@c9bd187…` (`flake = false`), built by
  `build/basic-memory-runtime-prototype.nix` via `pyproject-nix`/`uv2nix`. **Not** from PyPI at runtime.
- **Contributes:** document indexing + semantic search over MCP stdio (`bm_search`, `bm_read`, plus write tools —
  **broker rejects all write tools**).
- **Integration:** SOT never points it at `library/`. `agent-mirror.sh` prepares a disposable mirror because Basic
  Memory **rewrites files** to add permalinks (observed: read-only index of the live vault failed with `EACCES`, 0/6
  indexed, fixture checksums unchanged). Prepared copy indexed read-only → 6/6 indexed, 0 failures, files
  byte-identical.

---

## 8 (cont.) — NoteDiscovery (human web UI)

### NoteDiscovery — from source, via the flake (`build/notediscovery.nix`)

- **Source:** pinned GitHub tag `gamosoft/NoteDiscovery@v0.36.0` (`flake = false`), built from source with nixpkgs
  **Python 3.12** packages. No official flake exists upstream.
- **Contributes:** browser CRUD over `library/public/` only; templates; password gate (**browser only, not Git** — repo
  access is a separate plane).
- **Launcher:** runner starts `uvicorn backend.main:app` with a generated `config.yaml` in the state dir
  (`NOTEDISCOVERY_CONFIG` override added for Nix read-only store; upstream `run.py` is **not** used because it creates
  writable dirs relative to cwd). SOT frontend patch defaults template notes to `memory/` and sets app version
  `0.36.0+sot1` (cache-bust).

_Refs: `flake.nix` · `build/notediscovery.nix` · `build/basic-memory-runtime-prototype.nix` ·
`documentation/notediscovery.md` · `documentation/agent-access.md`._

---

## 9. Rules & skills — the Phase 5 core

### Rules (always in force)

Frontmatter: non-empty one-line `summary`, `scope` map (`languages`, `paths`, `tasks`, `projects` — string lists),
positive-integer `version`, optional `always` (default false), `enforced_by` (mechanical checks). **All** supplied scope
dimensions must match; values within a list are alternatives; missing context does **not** match a rule that declares
that dimension. `projects` matches only an explicitly supplied slug (never inferred from paths).

### Skills (fetched on demand)

Frontmatter: `description` (when to use), `tools`, `agents`, `secrets` (**names only**), `version`, `status`
(`draft|active|deprecated`), optional `companion` (ID of a private skill). **Bundles:** `<vis>/skills/<name>/SKILL.md` +
sidecars; directory name == frontmatter `name`; `metadata.sot` holds single-quoted JSON SOT record. Validator bounds
bundles (file count/size/depth/time) and scans every file for credential patterns **without printing matched content**.

### Delivery (broker tools)

- `sot_rules_select {project, language?, path?, task?}` → summaries + paths + `snapshot_commit` (scans `rules/` only,
  ≤50 results, fail-closed above, 5 s limit). Then fetch body via `bm_read exact_source=true`.
- `sot_skills_select {id?}` → active **public** standalone skills. `sot_owner_skills_select {visibility, id?}` →
  owner-vault **internal/private** only (public broker never exposes it). Both return snapshot commit. Bundles served
  via SEP-2640 `skills/list|get` + `resources/list|read` (validates manifest, client verifies digest).
- **Budget:** always-on rules capped at **2,048 bytes / 512 `o200k_base` tokens** (`build/check-rules-budget.sh`, pinned
  `tiktoken==0.12.0` + SHA-256-pinned vocabulary). Current Rust core: 854 bytes / 217 tokens. Summaries first; bodies on
  demand.

_Refs: `documentation/schema.md` §Rule/Skill Fields · `documentation/rule-selection.md` · `documentation/skills.md` ·
`controller/src/vault/{rules,skills,skills_api}.rs`._

---

## 10. Connecting an agent

**In the app:** Vault Search → **Connect an app** → pick client → review private-vault grant → **Connect**. Installers
merge **only** the named server entry into the **user-level** config (atomic write, other settings preserved; conflict =
reported, config untouched; symlinked/invalid config refused). **Verify connection** exercises MCP init + tool
discovery + search (and read, if a match is found).

| Client | Config file | Server name | Install |
| --- | --- | --- | --- |
| Codex (desktop/CLI/IDE) | `~/.codex/config.toml` (`mcp_servers`) | `source_of_truth` | merge TOML |
| Pi | `~/.pi/agent/mcp.json` (`mcpServers`) | `source-of-truth` | merge JSON |
| Hermes | `~/.hermes/config.yaml` (`mcp_servers`) | `source-of-truth` | native CLI |
| VS Code Copilot Global | `$COPILOT_HOME/mcp-config.json` (`mcpServers`) | `source-of-truth` | merge JSON |

- After connecting, **restart/reload** the client (Pi: `/reload`; Hermes: `/reload mcp`). Each client process sends
  requests through the broker, so refresh needs no restart.
- **Standalone mode:** `build/agent-mirror.sh` creates a separate frozen-snapshot launcher; refresh = new snapshot + new
  launcher path. (Two distinct connection modes — don't confuse them.)
- ⚠️ Connect **only** clients authorised to read **all committed vault entries including `private/`**. The broker runs
  as the owning user — no per-agent isolation yet.

_Refs: `documentation/agent-access.md` §Connect an app · `controller/src/vault/connect.rs`._

---

## 11. Repository structure & runtime dependencies

```text
source-of-truth/            # repo root: tooling, docs, scripts
├── library/                # THE VAULT (canonical); becomes a sample vault once decoupled
│   ├── public/ internal/ private/
├── documentation/          # schema, agent-access, notediscovery, rules, handoffs
├── build/                  # flake modules (lib.nix, rust.nix, notediscovery.nix…) + POSIX sh runners
├── configuration/          # sot-configuration crate (+ toolchain binary; build.rs generates constants)
├── controller/             # sot-controller: web, NoteDiscovery, broker, vault service lifecycle
├── interfaces/
│   ├── cli/                # sot-cli binary (app entry point)
│   └── web/
│       ├── shared/         # sot-web-shared: page content/CSS/JS, vault-search API types
│       └── topcoat/        # sot-web-topcoat: Topcoat server/pages (Tailwind via tailwindcss CLI)
└── macros/                 # sot-macros: export_tree! / export_module! prelude machinery
```

**Workspace crates:** `sot-configuration`, `sot-controller`, `sot-macros`, `sot-cli`, `sot-web-shared`,
`sot-web-topcoat`, `toolchain`. All publish **preludes** (`__internal::prelude` crate-private; public prelude =
contextual names) and a `Result`/`Error`/`Report` `error` module — enforced by `build/check-error-exports.py`,
`build/check-rust-public-prelude.py`, `build/check-rust-entry-points.py`, `build/check-rust-api.py` (see
`documentation/rust-path-review.md`, `documentation/rust-entry-points.md`). Entry points hold orchestration only;
checkers scope `main()` bodies.

**Key runtime deps:** Nix shell (Rust nightly pinned by `Cargo.toml` metadata, Python 3.12 + `ruamel.yaml==0.19.1`,
`tiktoken==0.12.0`, `rumdl`, `bwrap`, `git`); **Basic Memory 1.0.0** (pinned commit, flake-built);
**NoteDiscovery v0.36.0** (pinned tag); embedding model via FastEmbed cache (`SOT_MODEL_CACHE_SEED`, `HF_HOME`) — first
build may download the model.

_Refs: `Cargo.toml` · `flake.nix` · `documentation/rust-path-review.md` · `documentation/baseline.md`._

---

## 12. Development checks

| Command | What it does |
| --- | --- |
| `.check` | `cargo test --workspace` + `cargo clippy -D warnings` + `check-rust-api.py` + `nix fmt --fail-on-change` (incl. Markdown `rumdl`) + `validate-vault.sh` + `check-rules-budget.sh` |
| `.test` | Shell regression suites (local ports; separate from `nix flake check`) |
| `.test --rust` | Workspace tests only |
| `.test --all` | Both; `--watch` reruns on source change |
| `build/toolchain.sh describe\|check` | Show / verify selected toolchain |
| `nix flake check` | Flake checks: fmt, NoteDiscovery template-placement, Basic Memory runtime/version, FastEmbed offline-model + offline-MCP probes (Linux) |

Other shortcuts: `.fmt`, `.lint`, `.fix`, `.clean --cargo`, `.status`, `.init`, `.dump` (tracked files excl. vault),
`.commit MSG` (stage+commit+push), `.mark MSG` (only if dirty). Formatting/fixes never auto-commit.

**Before reporting Rust work done** (per `AGENTS.md`): run build + behaviour tests + formatter + Clippy; for new library
crates also generate rustdoc JSON (private items, pinned toolchain) and run the three `build/check-*.py` checkers;
`cargo rustc --lib -- -D missing_docs`; Clippy with `-D clippy::map_err_ignore`.

_Refs: `build/check.sh` · `build/test.sh` · `AGENTS.md`._

---

## 13. Security & visibility boundaries — what a developer must know

- **Three planes, three gates:** (1) **Git repo access** = full visibility (private included) — grant accordingly. (2)
  **NoteDiscovery password** = browser only; never mount anything but `library/public/`; a public entry outside
  `public/` or non-public inside it is a validator violation. (3) **Broker/MCP** = owner-user identity, read-only tools
  only; connect only clients authorised for the whole vault.
- **Public may point to private, never contain it.** Public skill + private `companion`: validator rejects exact
  full-body copies, flags ≥160-byte contiguous excerpts for **owner review**, enforces size/byte limits, and never
  prints private text. Documented limits: <160-byte excerpts, paraphrases, reordered text, unreferenced public skills
  are **not** detected. Owner review (ID/title/metadata/sidecars vs private source) is an obligation, not a guarantee.
  Owner accepted this boundary 2026-12-10 (`documentation/schema.md`).
- **No secrets in entries — ever.** Validator can't distinguish every secret-like string; skills name identifiers only;

## the broker resolves/injects **nothing** at runtime (future sops-nix handoff, Phases 8–12)

## 13 (cont.) — Security boundaries (continued)

- **Canonical files are never mutated by indexing:** mirror is a disposable copy; file permissions + read-only
  Bubblewrap mount guard against accidents, **not** against the owning user/root. Snapshots are point-in-time verified
  trees.
- **State stays out of the vault:** mirror/index state under `$XDG_STATE_HOME/sot/vault/<id>/` (0700/0600,
  symlink-refusing, owner-marked, locked); never inside the checkout. Machine-specific values (paths, ports, tokens)
  live in config/env, never code.

_Refs: `documentation/schema.md` §Visibility · `documentation/agent-access.md` §Visibility and Access ·
`controller/src/vault/snapshot.rs`._

---

## 14. Status — what works, what's experimental, what's planned

**✅ Works today (evidence in `documentation/baseline.md`, ROADMAP Phases 1–4 re-verified):**

- Canonical store, schema validation, visibility layout, templates, `vault-commit.sh`.
- Read-only agent access: Codex, Pi, Hermes verified end-to-end (search+read, refresh in same session); VS Code/Cursor
  partial — Cursor tool-listing re-verification deferred to Phase 16.
- NoteDiscovery UI + app Vault Search (edit/save, conflict 409, refresh, reuse-one-BMP-session, 123–135 ms warm searches
  in trial).
- Vault provisioning A/B/C (local / +GitHub/GitLab remote / existing-clone) via CLI + headless web — setup does **not**
  push.
- Rules/skills: Phase 5 largely built — scoped Rust rules + budgets, public/owner skill selection + pinned reads,
  bundles (validator + SEP-2640 + CLI materializer; native auto-activation still open).
- Fresh-clone CI gate: isolated clone passed `nix develop`/`.check`/`.test --all`/`nix flake check`.

---

## 14 (cont.) — Experimental, unverified & planned

**🔬 Experimental / unverified:**

- **Docker** (see §15) — startup/private-access/Vault Search/persistence need end-to-end verification.
- Full cross-machine (fresh VM/container) test at Phase 4 final gate — **not yet run**; “Known-Good State” still
  unwritten.
- Collaborator browser trial + HTTP 409 frequency observation — Phase 16.
- Public-broker client activation & refresh; skill bundle native activation/refresh.
- Prompt-cache reuse proven only for one local Ollama probe (303/304 cached tokens), not cross-agent/product level.

**🔲 Planned (do not treat as capabilities):** Phase 6 vault decoupling · 7 checkpoint layer · 8 agent write path
(proposals on branch) · 9 operational store (libsql) · 10 durable runner · 11 observability/tool registry · 12 server
deployment (NixOS module, per-agent creds) · 13 publishing/Google Docs · 14 BYO models · 15 agent/swarm layer · 16
scale/stability.

_Refs: `ROADMAP.md` · `documentation/baseline.md` · `README.md` §Status._

---

## 15. Docker usage path — experimental, read this before relying on it

**Status today:** image + compose exist in the checkout (`Dockerfile`, `compose.yaml`, `compose.bubblewrap.yaml`,
`docker-entrypoint.sh`); README marks the workflow **experimental** — startup, private access, Vault Search, and
persistence still need end-to-end verification. **Separate Docker work is in progress in this checkout** (uncommitted
changes to these files) — this deck describes the committed/intended shape; check `git status` before building.

```sh
docker compose up --build                       # standard (preferred)
docker compose -f compose.yaml -f compose.bubblewrap.yaml up --build  # override if namespaces denied
docker compose down        # stop (preserves volumes) — NEVER `down -v` casually
```

- **Published (loopback only):** `127.0.0.1:4261` = public Notes-facing; `127.0.0.1:4262` = private authenticated Vault
  Search. Prints a **one-use bootstrap URL** for 4262 (expires after use or 90 s) — treat as a credential.

---

## 15 (cont.) — Docker prerequisites, persistence, verification

- **Host prerequisites (Linux):** `kernel.unprivileged_userns_clone=1`; `/dev/fuse` present (compose mounts it);
  rootless needs subuid/subgid ranges. **Docker Desktop / Windows / macOS:** Vault Search unavailable (nested
  userns/mounts unsupported); public Notes on 4261 may still work.
- **Bubblewrap override** adds `SYS_ADMIN`/`DAC_OVERRIDE`/`SYS_RESOURCE`, `seccomp:unconfined`, `/dev/fuse` — a broader
  isolation tradeoff; not recommended on untrusted/shared hosts. Try standard compose first.
- **Persistence:** named volumes `source-of-truth-vault` (`/vault`, sample vault copied + private Git init on first
  start), `source-of-truth-state` (`/state`, mirror/index), `source-of-truth-models` (`/opt/sot/models`). Recreate
  preserves all three. Image builds `sot-cli` (Rust slim) and installs pinned `basic-memory==1.0.0` +
  `NoteDiscovery@v0.36.0` into `/opt/sot/venv`; entrypoint probes Bubblewrap and fails if isolation unavailable.

**Verify like a collaborator:** `docker info`, `docker run --rm hello-world`, `docker compose version`; build + open
4261; open one-use URL within 90 s; wait for indexing, search a sample entry; edit a disposable note; `down`/`up` and
confirm the edit survives; `docker compose ps`. Record first failure + redacted logs.

_Refs: `README.md` §Docker · `Dockerfile` · `compose.yaml` · `compose.bubblewrap.yaml` · `docker-entrypoint.sh`._

---

## 16. Where to trace everything (source map)

| Topic | Source of truth |
| --- | --- |
| Entry schema, visibility, lifecycle | `documentation/schema.md` · validator `build/validate-vault.sh` |
| Agent access, broker lifecycle, fixtures | `documentation/agent-access.md` · `controller/src/vault/broker.rs` |
| Connect-an-app installers | `controller/src/vault/connect.rs` · `interfaces/web/shared/src/content/` |
| Snapshot/mirror/index preparation | `controller/src/vault/{service,snapshot,mcp}.rs` · `build/agent-mirror.sh` |
| Rules selection & budgets | `documentation/rule-selection.md` · `build/select-rules.py` · `build/check-rules-budget.sh` |
| Skills & secret handoff | `documentation/skills.md` · `documentation/skill-bundles.md` · `controller/src/vault/skills*.rs` |
| NoteDiscovery runtime | `documentation/notediscovery.md` · `build/notediscovery.nix` · `build/notediscovery.sh` |
| App↔NoteDiscovery lifecycle | `controller/src/{app,supervisor,registry}.rs` · `build/web.sh` |
| Verified evidence / baseline | `documentation/baseline.md` · `ROADMAP.md` Phases 1–5 |
| Docker | `Dockerfile` · `compose*.yaml` · `docker-entrypoint.sh` · `README.md` §Docker |

**Developer rule of thumb:** if it isn't in a vault Markdown file, it isn't canonical — it's a derived cache with a
rebuild path. If a claim matters, check `documentation/baseline.md` for its evidence tier (compilation ≠ HTTP check ≠
browser acceptance ≠ deployment).

---

## One-page mental model

```text
library/ (Markdown, Git)  ──►  validate-vault.sh  ──►  vault-commit.sh ──► Git HEAD
        │                                                              │
        ├─► NoteDiscovery (public/ only, browser)                      │
        └─► git archive HEAD ─► mirror ─► Basic Memory index ─► Broker (MCP stdio)
                                                              │
                                          bm_search / bm_read / sot_rules_select /
                                          sot_skills_select / sot_owner_skills_select
                                                              │
                                          ┌───────────────────┴───────────────────┐
                                          │ exact_source + snapshot_commit pin    │
                                          │ → original bytes + SHA-256            │
                                          └───────────────────────────────────────┘
Refresh: atomic current-launcher switch → same launcher path, new snapshot.
Docker: experimental (Linux + userns + /dev/fuse); 4261 public / 4262 private bootstrap.
```

_Questions? Start from `README.md` → `documentation/agent-access.md` → `documentation/baseline.md`._
