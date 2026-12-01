# SOT: Source of Truth

A cloneable, Git-backed Markdown vault starter for building a **single source of truth** for AI agent memory and human
knowledge.

SOT starts with the canonical storage layer: plain Markdown files with YAML frontmatter. Other tools and interfaces can
build on top of those files. The landing page introduces the project; vault browsing, MCP integrations, and publishing
workflows are planned as later layers.

## Design Principles

- **Files are authoritative.** Plain Markdown on disk is the source of truth.
- **Git provides history.** Track changes and back up the vault to a private remote.
- **Tools are replaceable.** Interfaces, indexes, and integrations are derived from the files, not separate sources of
  truth.
- **Start simple.** Clone the base and adapt it to your team and tools.

## Project Structure

```text
source-of-truth/          # repository root: tooling, docs, scripts
├── library/              # the vault (canonical store)
│   ├── public/           # content for shared interfaces (must be visibility: public)
│   ├── internal/         # content for repository users and agents (must be visibility: internal)
│   └── private/          # never exposed to shared interfaces (must be visibility: private)
├── documentation/        # schema, roadmap
├── .build/               # check.sh, validate-vault.sh, env.sh, toolchain.sh
├── configuration/        # shared config crate (vault root, toolchain, app metadata)
├── controller/           # web and NoteDiscovery process lifecycle
├── interfaces/           # command-line entry point and web interface
└── macros/               # shared Rust macros
```

## Architecture

| Layer | Component | Role |
|-------|-----------|------|
| Canonical store | Markdown files with YAML frontmatter | The single source of truth |
| History and backup | Git and a private remote | Versioning and backup |
| Agent access | MCP integration, planned | Read and write access for AI tools |
| Human interface | Web landing page; vault interface planned | Introduce the project and eventually browse and edit the vault |
| Publishing | Publishing workflow, planned | Publish selected vault content |

## Quick Start

1. Clone this repository as the starting point for your own vault.
2. Customize the directory structure and conventions for your needs.
3. Commit changes to Git and configure a private remote for backup.
4. Connect your preferred agent tools or interfaces as those integrations become available.

## Development

Install Nix with flakes enabled, then run `nix develop`. With direnv installed,
run `direnv allow` to load the same shell and generate project shortcuts. Run
`.help` (or `sot-help`) to see the project, toolchain, and available commands.
Rust and its components are pinned in `Cargo.toml`; update that metadata and
`flake.lock` together when changing the toolchain.

Run `.check` (or `sot-check`) from the development shell to test, lint, and check
formatting, including Markdown with rumdl. `.build/toolchain.sh describe` shows
the selected toolchain; `.build/toolchain.sh check` checks the active compiler
and components. Run `.test` (or `sot-test`) to run the shell regression
suites; these use local ports and are separate from `nix flake check`. Use
`.test --rust` for workspace tests, `.test --all` for both, and add `--watch`
to rerun the chosen tests when sources change.

.build/validate-vault.sh enforces the entry schema on every Markdown file under library/. It runs as part of
.build/check.sh and prints vault: N entries valid on success. The schema is documented in documentation/schema.md.

Source `.build/env.sh` to set `SOT_VAULT_ROOT` to this checkout's `library/`
when it is not already set. The configuration crate also exposes the project
name, environment prefix, and default vault path as generated constants.

Open `Source of Truth.desktop` from the checkout in your Linux file manager, or use `.web` (or `sot-web`). Choose
**Vault Search** in the browser. Startup prepares a searchable snapshot of the committed vault in the background. Use
**Refresh index** after committing changes. See
[Agent Access](documentation/agent-access.md#vault-search-in-the-app) for local runtime and storage details.

`cargo run` or `.web --headless` serves the public app at `http://127.0.0.1:4261`. If that port is busy, the launcher
chooses the next available port and prints its URL. Set `PORT` to require a specific port. `.web` starts or restarts the
local app and opens a browser only on first use. An existing tab can reload at the printed Local address after a
rebuild. Use `.web --browser` to deliberately open another tab, or `.web --stop` to stop the app. `.watch` and `.dev`
restart the local app when source files change. Use `.watch --headless` to watch the public app. By default, the unified
application also starts NoteDiscovery for the public notes link and stops it when the web server stops. An existing
NoteDiscovery instance stays running. Set `SOT_NOTES_URL` to use another notes URL, or set it to an empty value to hide
the link. The page content and CSS live in `interfaces/web/shared`; the Topcoat adapter is in `interfaces/web/topcoat`.
The Nix shell supplies the Tailwind CLI used to generate the shared Tailwind stylesheet during the adapter build.
Outside the Nix shell, the build uses `TAILWIND_CLI` or `tailwindcss` on `PATH`; if neither is available, Topcoat
downloads its checksum-verified default CLI. The Rust application starts NoteDiscovery itself when a notes URL is not
provided. The Nix development shell supplies `NOTEDISCOVERY_SRC` and `NOTEDISCOVERY_PYTHON`; outside it, set those
variables to a NoteDiscovery installation and its Python environment. The unified launcher currently accepts loopback
`HOST` values for NoteDiscovery.

Other shortcuts include `.run` (`--watch` enables watching), `.fmt`, `.lint`,
`.fix`, `.clean --cargo`, `.status`, `.init`, and `.dump`. `.dump` prints tracked
source files, excluding the vault. `.commit MESSAGE` stages all changes, commits,
and pushes; `.mark MESSAGE` does the same only when the tree is dirty. Formatting
and fixes do not create commits automatically. Run `.help` for all shortcuts.
`PRJ_SCRIPTS` identifies the scripts directory; `PRJ_BUILDIR` is an alias. If
both are set, `PRJ_SCRIPTS` takes precedence.

## Status

**Early-stage base.** This repository establishes the initial storage layer and conventions. A vault interface and
additional integrations are planned. See [roadmap](./documentation/roadmap.md) for the milestones.

## License

[MIT](./LICENSE)
