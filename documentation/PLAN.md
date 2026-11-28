# SOT - Project Plan

## Phase 1: Canonical Store (Current)

- [x] Architecture settled: git-backed Markdown vault, private remote, visibility enforced by mount point
- [x] Tooling chosen: NoteDiscovery (human UI), Basic Memory (agent MCP), git (history/backup)
- [ ] Initialize repository with README, LICENSE, .gitignore, PLAN
- [ ] Define schema: entry types, required frontmatter fields, visibility levels, lifecycle states
- [ ] Set up vault directory structure (`entries/`, `public/`, `private/`, `.meta/`)
- [ ] Document Basic Memory configuration (stdio + HTTP)
- [ ] Document NoteDiscovery deployment (Docker, mount `public/`)

## Phase 2: Agent Access

- [ ] Verify Basic Memory indexes the vault correctly
- [ ] Document connection strings for: Cursor, Claude Code, Codex, Hermes, Pi, etc.
- [ ] Test concurrent write behavior; document conflict avoidance rules

## Phase 3: Human UI

- [ ] Deploy NoteDiscovery, verify it writes plain `.md` files
- [ ] Test non-technical user flow
- [ ] Document authentication and mount-point visibility enforcement

## Phase 4: Publishing Pipeline

- [ ] Design one-way publish: vault → Google Docs (or Workspace MCP)
- [ ] Write back URL + git commit hash to frontmatter
- [ ] Define `reviewed_by` gate for first publish

## Phase 5: Durability

- [ ] Test restore from git clone to working Basic Memory + NoteDiscovery instance
- [ ] Document backup schedule and off-site strategy
