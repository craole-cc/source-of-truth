# SOT: Roadmap

**Decision recorded:** SOT integrates existing tools for the vault stack rather than building its own vault UI.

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

## Phase 2: Agent Access (Current)

- [ ] Verify Basic Memory indexes `library/` correctly (stdio).
  Basic Memory 1.0.0 initialized over stdio in an isolated trial, but indexed none of the six read-only examples:
  it attempted to add canonical permalinks and was denied write access, even with `ensure_frontmatter_on_sync` disabled.
  All six fixture files remained byte-identical. Use only disposable fixtures for Basic Memory while this is unresolved.
  See [Agent Access](agent-access.md).
- [ ] Document and verify connections for Cursor, Claude Code, Codex, Hermes, and Pi.
  Configuration guidance is documented; individual client connections and live-vault indexing remain unverified.
- [x] Test concurrent writes within one MCP server session and document conflict rules.
  Tests used a disposable writable project. Independent server processes remain untested.
- [ ] Verify a deployable Basic Memory configuration keeps its index and temporary state outside `library/`.
  The isolated trial placed its configuration, database, and logs outside the fixture; this does not establish every
  deployment's paths.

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

## Phase 4: Publishing Pipeline

- [ ] One-way publish: vault → Google Docs.
- [ ] Write back URL + git commit hash to `published` frontmatter.
- [ ] `reviewed_by` gate before first publish.
- [ ] No automatic import from the target suite.

## Phase 5: Durability

- [ ] Test restore: clone repo → new Basic Memory + NoteDiscovery instance → works.
- [ ] Document backup schedule and off-site strategy.
