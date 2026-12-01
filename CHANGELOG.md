# Changelog

All notable changes to this project will be documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.0.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## `[Unreleased]`

### Added

- [CONTRIBUTING.md](CONTRIBUTING.md): project conventions, development workflow, and contribution guidelines.
- Add project development shortcuts and shell helpers under [.build/](.build/):
  - [`.build/env.sh`](.build/env.sh) initializes project environment variables and generates `.name` and
    project-prefixed shortcuts.
  - [`.build/test.sh`](.build/test.sh) runs the shell regression suites, with options for Rust tests and watch mode.
  - [`.build/web.sh`](.build/web.sh) and [`.build/watch.sh`](.build/watch.sh) start the application or restart it when
    sources change.
  - [`.build/status.sh`](.build/status.sh) reports Git status, optionally fetching first.
- Add server lifecycle helpers in [`.build/serve.sh`](.build/serve.sh) for named instances, port selection, and
  process-group cleanup.
- Add the Rust application orchestrator in [`interfaces/cli/src/main.rs`](interfaces/cli/src/main.rs), serving the
  landing page and starting NoteDiscovery for public notes. Public-note links are available in the
  [web interface](interfaces/web/shared/src/home.rs).
- Add shell regression suites under [tests/](tests/):
  - [environment initialization](tests/environment.sh)
  - [server lifecycle](tests/serve.sh)
  - [vault validation](tests/validate-vault.sh)
  - [public-note commits](tests/vault-commit.sh)
  - [watch behavior](tests/watch.sh)
- Add the POSIX sh [NoteDiscovery runner](.build/notediscovery.sh), extracted from [flake.nix](flake.nix):
  - Resolve and verify the public notes directory ([`library/public/`](library/public/)); keep `SOT_STATE_DIR` outside
    the repository.
  - Load `notediscovery.env` with symlink protection, and validate `HOST` and `PORT` using POSIX-compatible patterns.
  - Require authentication on non-loopback binds.
  - Generate the secret key with `od` and `tr`, and generate configuration with a shell heredoc instead of Python.
  - Restrict `allowed_origins` to the bind origin and pass through optional `MCP_ENABLED` (default `false`).
  - Support `NOTEDISCOVERY_PYTHON` (default `python3`) and `NOTEDISCOVERY_SRC` (containing `backend/`, `frontend/`,
    `themes/`, and `locales/`).
- Split the NoteDiscovery package derivation into [`.build/notediscovery.nix`](.build/notediscovery.nix).
- Document the outside-Nix runtime and its environment variables in
  [documentation/notediscovery.md](documentation/notediscovery.md), including use with a uv-managed virtual environment.

### Changed

- Vault layout now matches visibility (public, internal, private); entries/ removed.
- Simplify [flake.nix](flake.nix) to import [`.build/notediscovery.nix`](.build/notediscovery.nix) and expose a thin
  `writeShellApplication` wrapper that sets `NOTEDISCOVERY_PYTHON` and `NOTEDISCOVERY_SRC` before running the shell
  runner.
- Remove inline Python configuration and secret generation, plus Bash-specific syntax (`[[ ]]`, `${var,,}`, and `=~`)
  from the NoteDiscovery runner.
- Generate development shortcuts as `.name` commands and project-prefixed aliases in the development shell; `.help`
  lists available commands.

### Fixed

- Restrict NoteDiscovery `allowed_origins` to the bind origin instead of `["*"]`.
- Support running the NoteDiscovery shell runner outside Nix with a Git checkout and uv-managed virtual environment.

## `[0.1.0]` - 2025-11-28

### Added

- Initial repository structure: [`library/`](library/) (entries, public, private, .meta),
  [`documentation/`](documentation/), and [`.build/`](.build/).
- Schema document (`documentation/schema.md`) with entry types, required frontmatter fields, visibility levels,
  lifecycle states.
- Example entries under `library/entries/` (one per type).
- Frontmatter validator (`.build/validate-vault.sh`) enforcing schema, id format, uniqueness, and placement rules.
- Development flake with Rust toolchain, treefmt, and formatting/linting tools.
- [`README.md`](README.md), [`LICENSE`](LICENSE) (MIT), and the [roadmap](documentation/roadmap.md).
- Web landing page (`interfaces/web/`) with Topcoat adapter.
- NoteDiscovery integration (flake-built, pinned to v0.36.0) mounting `library/public/`.
- Basic Memory integration planning (MCP server).
