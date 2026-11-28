# SOT: Roadmap

**Decision recorded:** SOT integrates existing tools for the vault stack rather than building its own vault UI.

- **Human UI:** NoteDiscovery (self-hosted, browser-based), mounts `library/public/`.
- **Agent memory:** Basic Memory (MCP server), indexes all of `library/`.
- **Canonical store:** `library/` (plain Markdown, git-backed).
- **`configuration` crate:** shared config source (vault root, toolchain, app metadata).
- **`interfaces/web`:** parallel landing page, not part of Phases 1 to 5.
- **`interfaces/cli`:** placeholder; ignore until a phase names it.
- **Deployment:** no Docker required. The flake builds the binaries; a NixOS module or `nix run` wrapper serves them.
  Docker remains an option, not a dependency.

## Phase 1: Canonical Store (complete)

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
- [x] **Frontmatter validator**: POSIX shell at `scripts/validate-vault.sh`; enforces required fields, enum values,
      `id` format, uniqueness, and the placement rule. Wired into `check.sh`.
- [x] **Visibility contract**: operational details live in `documentation/schema.md` under "Visibility operations"; the
      rules themselves are in "Visibility levels".
- [x] **README/roadmap reconciliation:** both documents agree with the repository contents and Phase 1 scope.

## Phase 2: Agent Access (current)

- [ ] Verify Basic Memory indexes `library/` correctly (stdio).
- [ ] Document connection for: Cursor, Claude Code, Codex, Hermes, Pi.
- [ ] Test concurrent writes; document conflict rules.
- [ ] Document that Basic Memory's index lives outside `library/` (gitignored).

## Phase 3: Human UI

- [ ] Deploy NoteDiscovery, mount `library/public/`.
- [ ] Verify NoteDiscovery writes plain `.md` (not SQLite).
- [ ] Test non-technical user flow: open link, edit, save, see file change on disk.
- [ ] Document auth (single password) and the mount-point visibility rule.

## Phase 4: Publishing Pipeline

- [ ] One-way publish: vault → Google Docs.
- [ ] Write back URL + git commit hash to `published` frontmatter.
- [ ] `reviewed_by` gate before first publish.
- [ ] No automatic import from the target suite.

## Phase 5: Durability

- [ ] Test restore: clone repo → new Basic Memory + NoteDiscovery instance → works.
- [ ] Document backup schedule and off-site strategy.
