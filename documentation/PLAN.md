# SOT — Project Plan

**Decision recorded:** SOT integrates existing tools rather than building its own UI.

- Human UI: NoteDiscovery (self-hosted, browser-based)
- Agent memory: Basic Memory (MCP server)
- Canonical store: `library/` (plain Markdown, git-backed)
- `configuration` crate: shared config source (vault root, toolchain, app metadata). Keep.
- `interfaces/web`, `interfaces/cli`: **not part of the plan.** Park or remove.

## Phase 1: Canonical Store (current)

Goal: the vault is defined, documented, and enforceable. No UI, no MCP yet.

- [x] Repo initialized, MIT license, README, PLAN
- [x] Git-backed vault skeleton at `library/` (`entries/`, `public/`, `private/`, `.meta/`)
- [x] Dev toolchain: flake, treefmt, check.sh, PRJ_ROOT contract
- [ ] **Schema document** (`documentation/schema.md`):
  - entry types: fact, preference, decision, project, person, procedure
  - required frontmatter fields: id, type, title, created, modified, author, source_tool, visibility, lifecycle, tags, supersedes, superseded_by, expires, published
  - visibility levels: private, internal, public
  - lifecycle states: draft, active, superseded, expired
  - file naming convention
- [ ] **Example entries** under `library/entries/` conforming to the schema (one per type, minimum: one decision, one procedure)
- [ ] **Visibility contract** (`documentation/visibility.md`):
  - NoteDiscovery mounts `library/public/` only
  - `library/private/` is never exposed to the web UI
  - Basic Memory indexes the whole tree
  - repo access == full visibility; NoteDiscovery password != git access
- [ ] **Frontmatter validator** — minimal, POSIX shell or Rust binary; fails if a `.md` under `library/` is missing required fields or has invalid visibility/lifecycle values. Wired into `check.sh`.
- [ ] **README and PLAN agree** with the repo contents. `interfaces/web` and `interfaces/cli` removed or explicitly marked as out of scope.

## Phase 2: Agent Access

- [ ] Verify Basic Memory indexes `library/` correctly (stdio)
- [ ] Document connection for: Cursor, Claude Code, Codex, Hermes, Pi
- [ ] Test concurrent writes; document conflict rules
- [ ] Document that Basic Memory's index lives outside `library/` (gitignored)

## Phase 3: Human UI

- [ ] Deploy NoteDiscovery (Docker), mount `library/public/`
- [ ] Verify NoteDiscovery writes plain `.md` (not SQLite)
- [ ] Test non-technical user flow: open link, edit, save, see file change on disk
- [ ] Document auth (single password) and the mount-point visibility rule

## Phase 4: Publishing Pipeline

- [ ] One-way publish: vault → Google Docs
- [ ] Write back URL + git commit hash to `published` frontmatter
- [ ] `reviewed_by` gate before first publish
- [ ] No automatic import from the target suite

## Phase 5: Durability

- [ ] Test restore: clone repo → new Basic Memory + NoteDiscovery instance → works
- [ ] Document backup schedule and off-site strategy
