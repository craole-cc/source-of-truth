# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## `[Unreleased]`

### Added

- [CONTRIBUTING.md](CONTRIBUTING.md) with project conventions, development workflow, and contribution guidelines.
- POSIX shell development helpers under `.build/`, including `.build/env.sh` for environment setup and generated shortcuts, `.build/test.sh` for shell regression suites, `.build/web.sh` and `.build/watch.sh` for running the app, and `.build/status.sh` for Git status.
- Server lifecycle helpers for starting, restarting, and stopping named application instances, with port selection and process-group cleanup.
- A Rust application orchestrator that serves the landing page and starts NoteDiscovery for public notes; public-note links are available from the web app.
- Shell regression suites in `tests/` for environment initialization, server lifecycle, vault validation, public-note commits, and watch behavior.
- [.build/notediscovery.sh](.build/notediscovery.sh): POSIX sh runner for NoteDiscovery, extracted from
  [flake.nix](flake.nix).
  - Notes directory check ([library/public/](library/public/) resolution and exact-match verification).
  - `SOT_STATE_DIR` handling with outside-repo enforcement.
  - Environment file loading (`notediscovery.env`) with symlink protection.
  - `HOST`/`PORT` validation with POSIX-compatible patterns.
  - Forced authentication on non-loopback binds.
  - Secret key generation via `od`/`tr` on `/dev/urandom` (no Python dependency).
  - Config generation via shell heredoc (no Python heredoc).
  - `allowed_origins` restricted to actual bind origin (not `*`).
  - Optional `MCP_ENABLED` passthrough (default `false`).
  - Runtime from env vars: `NOTEDISCOVERY_PYTHON` (default `python3`), `NOTEDISCOVERY_SRC` (source directory containing
    `backend/`, `frontend/`, `themes/`, `locales/`).
- `.build/notediscovery.nix`: NoteDiscovery package derivation split from `flake.nix`.
- Documentation updates in `documentation/notediscovery.md`:
  - Running outside Nix with uv-managed venv.
  - New environment variables `NOTEDISCOVERY_PYTHON`, `NOTEDISCOVERY_SRC`, `MCP_ENABLED`.

### Changed

- `flake.nix`: Simplified to import `.build/notediscovery.nix` and define a thin `writeShellApplication` wrapper that
  sets `NOTEDISCOVERY_PYTHON`/`NOTEDISCOVERY_SRC` and execs `.build/notediscovery.sh`.
- Removed inline Python config generation, Python-based secret key generation, and bashisms (`[[ ]]`, `${var,,}`, `=~`)
  from the runner.
- Development shortcuts are available as `.name` commands and project-prefixed aliases in the development shell; `.help` lists available commands.

### Fixed

- NoteDiscovery config now uses restrictive `allowed_origins` (bind origin) instead of `["*"]`.
- Runner works outside Nix against a git checkout + uv venv.

## `[0.1.0]` - 2025-11-28

### Added

- Initial repository structure: `library/` (entries, public, private, .meta), `documentation/`, `.build/`.
- Schema document (`documentation/schema.md`) with entry types, required frontmatter fields, visibility levels,
  lifecycle states.
- Example entries under `library/entries/` (one per type).
- Frontmatter validator (`.build/validate-vault.sh`) enforcing schema, id format, uniqueness, and placement rules.
- Development flake with Rust toolchain, treefmt, and formatting/linting tools.
- `README.md`, `LICENSE` (MIT), `roadmap.md`.
- Web landing page (`interfaces/web/`) with Topcoat adapter.
- NoteDiscovery integration (flake-built, pinned to v0.36.0) mounting `library/public/`.
- Basic Memory integration planning (MCP server).
