# SOT: Roadmap

**Decision recorded:** SOT integrates existing tools for the vault stack rather than building its own vault UI.

**Decision recorded:** The vault location is configurable. SOT must work against an external vault (separate private
repo, local path, or a server-hosted git clone) as its primary deployment shape; the `library/` in this repo becomes a
sample vault used for fixtures and demos.

- **Human UI:** NoteDiscovery (self-hosted, browser-based), flake-built from pinned upstream tag `v0.36.0`; mounts
  `library/public/`.
- **Agent memory:** Basic Memory (MCP server), intended to index all of `library/`.
- **Canonical store:** `library/` (plain Markdown, git-backed).
- **`configuration` crate:** shared config source (vault root, toolchain, app metadata).
- **Application:** `controller` manages the web server and NoteDiscovery for public notes. `interfaces/cli` is the
  default Cargo binary and dispatches start, restart, and stop commands to the controller.
- **Build and deployment:** `.build/` holds the flake modules and POSIX sh runners; the `nix run` wrapper serves
  NoteDiscovery via `.build/notediscovery.sh`. Docker remains optional.
- **Development workflow:** `.build/` also contains environment, check, test, formatting, lint, run, watch, server
  lifecycle, vault, and Git helpers. Source `.build/env.sh` or enter the Nix development shell to generate the `.help`
  and project-prefixed shortcuts.

## Phase 1: Canonical Store (Complete)

Goal: the vault is defined, documented, and enforceable. No UI, no MCP yet.

- [x] Repo initialized, MIT license, README, roadmap.
- [x] Git-backed vault skeleton at `library/` (`entries/`, `public/`, `private/`, `.meta/`).
- [x] Dev toolchain: flake, treefmt, `check.sh`, `PRJ_ROOT` contract.
- [x] **Schema document** (`documentation/schema.md`):
  - entry types: fact, preference, decision, project, person, procedure
  - required frontmatter fields: id, type, title, created, modified, author, source_tool, visibility, lifecycle, tags,
    supersedes, superseded_by, expires, published
  - visibility levels: private, internal, public
  - lifecycle states: draft, active, superseded, expired
  - file naming convention
- [x] **Example entries** under `library/entries/` conforming to the schema (one per type, minimum: one decision, one
      procedure).
- [x] **Frontmatter validator**: POSIX shell at `.build/validate-vault.sh`; enforces required fields, enum values,
      `id` format, uniqueness, and the placement rule. Wired into `check.sh`.
- [x] **Visibility contract**: operational details live in `documentation/schema.md` under "Visibility operations"; the
      rules themselves are in "Visibility levels".
- [x] **README/roadmap reconciliation:** both documents agree with the repository contents and Phase 1 scope.

## Phase 2: Agent Access (Complete)

- [x] Verify Basic Memory indexes a read-only mirror of the committed vault entries over stdio.
  Direct indexing failed because Basic Memory 1.0.0 attempted to add permalinks. A prepared mirror indexed all six
  entries into a fresh database. A sandboxed stdio server found all six, and the mirror's checksums stayed unchanged.
  See [Agent Access](agent-access.md).
- [x] Verify local MCP connections for Claude Code, Codex, Hermes, and Pi.
  Codex also retrieved a known entry through a tool call. See [Agent Access](agent-access.md) for each client's result.
- [x] Verify Cursor can connect to the read-only mirror and list its tools.
  Cursor CLI listed 12 tools using the generated stdio launcher and a temporary client configuration.
- [x] Test concurrent writes within one MCP server session and document conflict rules.
  Tests used a disposable writable project. Independent server processes remain untested.
- [x] Verify the supported Linux mirror workflow keeps the index and temporary state outside `library/`.
  The helper prepared a fresh snapshot and serving database. The generated launcher returned all six example
  entries over stdio, and all 12 mirrored Markdown files retained their checksums.

## Phase 3: Human UI

- [x] Deploy flake-built NoteDiscovery pinned to `v0.36.0`, mounting `library/public/` with `.build/notediscovery.sh`.
- [x] Add the Rust application orchestrator for the web landing page and NoteDiscovery, with shared server lifecycle
      controls and configurable ports.
- [x] Embed public-note entry points in the web application; `.web` starts and restarts the application, with `.watch`
      for source-triggered restarts.
- [x] Add project command shortcuts and shell regression suites for environment setup, server lifecycle, vault
      validation, vault commits, and watch behavior.
- [x] Refactor runner to `.build/notediscovery.sh` (POSIX sh): extracted from `flake.nix`, removed bashisms, Python
      heredoc, and Python secret generation; config via shell heredoc; `allowed_origins` restricted to bind origin;
      optional `MCP_ENABLED` passthrough.
- [x] Move package derivation to `.build/notediscovery.nix`; flake keeps only thin `writeShellApplication` wrapper in
      notediscovery.nix.
- [x] Document outside-Nix runtime (`NOTEDISCOVERY_PYTHON`, `NOTEDISCOVERY_SRC`, `MCP_ENABLED`) in
      `documentation/notediscovery.md`.
- [x] Verify plain `.md` writes through the API, including an existing-entry byte-preserving round trip and stale
  `base_hash` HTTP 409.
- [x] Test the browser edit flow: create from a template, edit, save, confirm the file on disk, and validate it.
- [ ] Try the browser edit flow with one real collaborator.
- [ ] Complete the development-browser acceptance follow-up in a disposable checkout: observe vault-index preparation
      while the homepage is open, trigger a `.watch` rebuild, reload the same Chromium tab, then run a fresh search and
      edit/save after reload. In the 2026-11-30 run, the homepage loaded before Vault Search; the search page showed
      **Search is ready** for commit `29ae710`. A synthetic uncommitted note was found and saved, and its saved body
      remained visible after `.watch` rebuilt and restarted the app. Reloading preserved the private URL and sign-in,
      and the tab inventory did not gain a tab. That run did not search or edit again after reload, and it did not
      capture the transient preparation state on the homepage. A follow-up run could not inspect its `file://` launch
      tab because browser policy blocked that protocol; access to the existing HTTP tab timed out. The fresh search,
      post-reload edit/save, and homepage preparation observation remain unverified.
- [x] Document authentication with a single shared password, forced on non-loopback binds, and the mount-point
      visibility rule.
- [x] Provide draft note templates for all six entry types in `library/public/_templates/`; the validator skips
  `_templates` under `library/public/`.
- [x] Provide `.build/vault-commit.sh` to validate, format changed public notes, update `modified`, and commit valid
  notes only. Deletions and renames require `--include-moves`; there is no watcher by design.
- [x] Warn in `vault-commit.sh` about deleted or renamed public notes.
- [ ] Observe how often collaborators encounter HTTP 409 save conflicts before considering real-time collaboration.

### Deferred

- [ ] Comments on documents: NoteDiscovery has none; sidecar comment files rendered by the Topcoat interface may work
  later.
- [ ] Simultaneous multi-user editing: NoteDiscovery detects conflicts but does not support co-editing; its shared
  password provides no user identities.
- [ ] Runtime fallback chain (local, Docker, Podman, then Nix): not needed while Nix is the supported path.

## Priority milestone before Phase 4: Shared Vault Memory

Goal: let local agent clients share the application's active read-only Basic Memory session through a stable stdio
connection, instead of starting separate index sessions for the same checkout.

Current evidence: the fixed-project broker passed query-only search/read checks and its project pin check. Isolated
Codex and Pi CLI sessions each found and read both a known note and a newly committed synthetic note. A retained
generic MCP stdio shim passed through a full app stop and restart with a changed `TMPDIR`, after the socket fix.
Hermes's isolated MCP test discovered the two tools, but retrieval was blocked by unavailable credentials. The VS Code
GUI and Pi's Super+A launch were unavailable through the UI. Normal-client and collaborator acceptance, including the
four-client committed-note refresh check, remain unverified.

- [ ] Expose only `bm_search` and `bm_read` through an owner-only local broker and generated stdio launcher; keep the
      broker scoped to the active checkout and mirror, and leave writes unavailable.
- [ ] Test the broker's stdio launcher with the four normal clients: Codex, Pi, Hermes, and VS Code. Verify each
      can search and read through the app-managed session.
- [ ] In a disposable checkout, add and commit a synthetic Markdown note, refresh the index, and verify all four
      clients can search for and read that note through the broker.
- [ ] Verify startup while the mirror is preparing, concurrent clients, index refresh and application restart, stale
      or unsafe socket paths, and rejection of write tools.
- [ ] Document client configuration and the broker lifecycle in [Agent Access](agent-access.md).

## Milestone: Vault Decoupling

- [ ] Make `SOT_VAULT_ROOT` the single source for the vault location; remove hardcoded `library/` assumptions from the
      configuration crate, controller, `.build/*.sh` scripts, and tests.
- [ ] Make `agent-mirror.sh`, `validate-vault.sh`, and `vault-commit.sh` operate on the vault's own git root rather
      than the app checkout.
- [ ] Move the example entries and public templates to a sample vault used by tests and demos.
- [ ] Document external-vault setups (private repo, local path, server clone synced via git) in documentation/ and
      update README project structure.
- [ ] Decide the directory layout: align directories with visibility (`public/`, `internal/`, `private/`, each with
      type subdirectories) or keep `entries/`; update schema.md and the validator accordingly. Note: do not rename
      `entries` to `generated`, since entries include manually authored content.

## Phase 4: Publishing Pipeline

- [ ] One-way publish: vault → Google Docs.
- [ ] Write back URL + git commit hash to `published` frontmatter.
- [ ] `reviewed_by` gate before first publish.
- [ ] No automatic import from the target suite.

## Phase 5: Durability

- [ ] Test restore: clone the app repo and the vault repo separately -> new Basic Memory + NoteDiscovery instance ->
      works.
- [ ] Document backup schedule and off-site strategy.
