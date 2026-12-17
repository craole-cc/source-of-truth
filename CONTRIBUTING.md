# Contributing to SOT

Thank you for considering a contribution.

This document describes the project conventions, the development workflow, and how to propose changes.

## Project Philosophy

- **Files are authoritative.** Plain Markdown on disk is the single source of truth.
- **Git provides history.** All changes are tracked; a private remote backs up the vault.
- **Tools are replaceable.** Interfaces and integrations are derived from the files, not separate sources of truth.
- **Start simple.** Clone the base and adapt it to your team and tools.

## Code of Conduct

By participating, you agree to uphold a respectful, inclusive environment.

Harassment, discrimination, or abusive behavior will not be tolerated.

## How to Contribute

### 1. Fork and Clone

```bash
git clone https://github.com/your-org/source-of-truth
cd source-of-truth
```

### 2. Install the Development Environment

This project uses Nix with flakes. Install Nix (with flakes enabled) and direnv, then:

```bash
direnv allow
```

This loads the development shell with the project toolchain and generates `.name` and project-prefixed command
shortcuts. Run `.help` to see the available commands and tool versions.

### 3. Run Checks Before Committing

```bash
.check
.test
```

`.check` runs:

- `cargo test --workspace --locked`
- `cargo clippy --workspace --all-targets --locked -- -D warnings`
- `nix fmt -- --fail-on-change`
- `cargo run --quiet -p xtask --bin validate-vault --locked` (Markdown frontmatter schema validation)

`.check` runs Rust tests, Clippy, formatting checks, and vault validation. `.test` runs the shell regression suites;
use `.test --all` to run those suites and Rust workspace tests. Run the commands relevant to your changes and include
their results in your contribution.

### 4. Make Your Changes

- Follow the existing code style (see **Style Guides** below).
- Write clear, conventional commit messages (see **Commit Messages**).
- Keep changes focused and atomic.

### 5. Submit a Pull Request

- Fill out the PR template (if one exists).
- Reference any related issues.
- Ensure CI passes.

## Development Commands

Run `.help` (or the project-prefixed help alias) in the development shell to see available shortcuts. Aliases are
generated from the scripts in `build/`.

| Command | Description |
|---------|-------------|
| `.help` | Show project metadata, tool versions, and available commands |
| `.check` | Run Rust tests, Clippy, formatting checks, and vault validation |
| `.test` | Run shell regression suites; accepts `--rust`, `--all`, and `--watch` |
| `.fmt` / `.lint` / `.fix` | Format the project, run Clippy plus Nix checks, or apply Clippy fixes |
| `.run` / `.serve` | Start or restart the unified app; `.run --watch` watches source files |
| `.serve --stop` | Stop the running app and its managed NoteDiscovery process |
| `.status` | Show Git status; accepts `--fetch` and `--verbose` |
| `cargo run -p xtask --bin validate-vault` | Validate Markdown frontmatter against the schema |
| `build/vault-commit.sh` | Validate, format, and commit public notes; `--dry-run` previews and `--include-moves` includes deletions or renames |
| `.commit MESSAGE` / `.mark MESSAGE` | Stage all changes, commit, and push; `.mark` does this only when the tree is dirty |

The shortcut scripts live in `build/`. Their `build/*.sh` forms can be run directly when the project environment is
available. Read script usage before passing options, especially for commands that commit or push.

## Style Guides

### Shell Scripts (`build/`)

- Use **POSIX sh** (`#!/bin/sh`) for portable shell helpers; avoid bash-specific syntax.
- Use `set -eu` for executable scripts unless a script has a documented reason to handle unset variables or command
  failures itself.
- Use `shellcheck` and `shfmt` (2-space indentation) for shell scripts.
- Add a `#DOC` header to scripts exposed as development shortcuts; it supplies the description shown by `.help`.
- Avoid bashisms: use `case` instead of `[[ ]]`, `tr` instead of `${var,,}`, `case`/`grep` instead of `=~`.

### Nix (`.nix` files, `flake.nix`)

- Follow the [nix-style](https://github.com/craole/nix-style) conventions used in this repo:
  - 2-space indentation.
  - Trailing commas in attrsets and lists.
  - `inherit` where appropriate.
  - Prefer the repository's shared Nix helpers where they simplify repeated code.
  - Sort imports and `inherit` statements alphabetically.

### Rust (`configuration/`, `interfaces/`)

- `rustfmt` (via treefmt).
- `clippy` with `-D warnings`.
- Edition 2021, MSRV pinned in `Cargo.toml`.

### Markdown (`notes/`)

- `rumdl` for linting (via treefmt).
- Frontmatter must conform to the schema in `notes/internal/docs/schema.md`.
- Use `typos` for spell checking.

### Commit Messages

Use clear commit messages and follow [Conventional Commits](https://www.conventionalcommits.org/):

```text
<type>(<scope>): <subject>

<body>

<footer>
```

Types: `feat`, `fix`, `docs`, `style`, `refactor`, `perf`, `test`, `chore`, `build`, `ci`.

Examples:

- `fix(validator): handle empty tags block correctly`
- `docs(notediscovery): add outside-Nix runtime instructions`
- `refactor(flake): move NoteDiscovery runner to build/`

## Vault Entries

If you add or modify entries under `notes/`:

- Follow the schema in `notes/internal/docs/schema.md`.
- Run `cargo run -p xtask --bin validate-vault` to verify.
- Use `build/vault-commit.sh` to validate, format, update `modified`, and commit.

## Running NoteDiscovery Outside Nix

The runner script `build/notediscovery.sh` is self-contained. See `notes/internal/docs/notediscovery.md` for instructions.

## License

By contributing, you agree that your contributions will be licensed under the [MIT License](LICENSE).
