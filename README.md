# SOT: Source of Truth

A cloneable, Git-backed Markdown vault starter for building a **single source of truth** for AI agent memory and human knowledge.

SOT starts with the canonical storage layer: plain Markdown files with YAML frontmatter. Other tools and interfaces can build on top of those files. The web frontend, MCP integrations, and publishing workflows are planned as later layers.

## Design principles

- **Files are authoritative.** Plain Markdown on disk is the source of truth.
- **Git provides history.** Track changes and back up the vault to a private remote.
- **Tools are replaceable.** Interfaces, indexes, and integrations are derived from the files, not separate sources of truth.
- **Start simple.** Clone the base and adapt it to your team and tools.

## Vault layout

```text
vault/
├── entries/   # Typed entries such as facts, decisions, people, and procedures
├── public/    # Content intended for future shared interfaces
├── private/   # Content that should not be exposed to shared interfaces
└── .meta/     # Derived indexes and metadata; gitignored
```

## Architecture

| Layer | Component | Role |
|-------|-----------|------|
| Canonical store | Markdown files with YAML frontmatter | The single source of truth |
| History and backup | Git and a private remote | Versioning and backup |
| Agent access | MCP integration, planned | Read and write access for AI tools |
| Human interface | Web frontend, planned | Browse and edit the vault |
| Publishing | Publishing workflow, planned | Publish selected vault content |

## Quick start

1. Clone this repository as the starting point for your own vault.
2. Customize the directory structure and conventions for your needs.
3. Commit changes to Git and configure a private remote for backup.
4. Connect your preferred agent tools or interfaces as those integrations become available.

## Status

**Early-stage base.** This repository establishes the initial storage layer and conventions. A web frontend and additional integrations are planned. See [PLAN.md](./documentation/PLAN.md) for the roadmap.

## License

MIT
