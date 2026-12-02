# NoteDiscovery

## Purpose

NoteDiscovery is the human-facing web UI for the vault. It mounts `library/public/` and provides the browser entry
point for non-technical collaborators. It is not the vault and does not own data.

## Deployment boundary

- Mount `library/public/` only; never mount `library/` or the repository root.
- Keep configuration outside the vault in a state directory, such as `~/.local/state/sot/notediscovery/` or the path
  provided by `SOT_STATE_DIR`. This keeps runtime files out of the canonical store.
- Do not read `private/` or `internal/`, or write outside `public/`. The NoteDiscovery password gates the web UI only;
  repository access is a separate plane.

## How it runs (flake-first)

NoteDiscovery is not in nixpkgs and has no official flake. SOT pins GitHub release tag `v0.36.0` and builds it from
source with nixpkgs Python 3.12 packages. The flake exposes `packages.notediscovery` and `apps.notediscovery`; the
runner starts `uvicorn backend.main:app` and points it at a generated configuration file in the state directory. The
runner does not use upstream `run.py`, which creates writable directories relative to its working directory. Docker is
not required or supported by this repository.

After `direnv allow`, run `.notediscovery` (or `sot-notediscovery`) from the
development shell and open `http://127.0.0.1:8000`. Run `.help` to list all
project shortcuts. A second launch prints the running URL; use
`.notediscovery --restart` or `.notediscovery --stop` to manage it. If the
default port is occupied, the launcher selects the next available port and
prints the URL. Set `PORT` to require a specific port.

The runtime requirements and `uvicorn[standard]` extras are available in nixpkgs and satisfy the upstream
`pyproject.toml` version ranges. Nixpkgs versions differ from some exact versions in upstream `requirements.txt`.

The upstream application normally finds `config.yaml` relative to its installed source. The flake package adds a
`NOTEDISCOVERY_CONFIG` override so the runner can use its state-directory configuration without writing to the Nix
store.

### Running outside Nix

The runner script `build/notediscovery.sh` is self-contained and can be executed against a git checkout plus a
uv-managed virtual environment, without Nix. Set the following environment variables:

- `PRJ_ROOT`: repository root (as usual, sourced via `build/env.sh`)
- `NOTEDISCOVERY_SRC`: path to the NoteDiscovery source directory containing `backend/`, `frontend/`, `themes/`,
  `locales/`
- `NOTEDISCOVERY_PYTHON` (optional): Python interpreter, defaults to `python3`
- `MCP_ENABLED` (optional): enable MCP over Streamable HTTP at `/mcp`, defaults to `false`

Example:

```bash
# In a checkout of gamosoft/NoteDiscovery v0.36.0
cd /path/to/NoteDiscovery
uv venv
uv pip install -e .
export NOTEDISCOVERY_SRC=$(pwd)
export NOTEDISCOVERY_PYTHON=$(uv python find)
export PRJ_ROOT=/path/to/sot
build/notediscovery.sh
```

## Configuration surface

- `SOT_STATE_DIR`: defaults to `~/.local/state/sot/notediscovery/`; contains the generated `config.yaml`,
  `plugins/`, and `notediscovery.env`.
- `notes_dir`: absolute path to `library/public/`, resolved from `PRJ_ROOT` and checked at startup.
- `plugins_dir`: `$SOT_STATE_DIR/plugins/`.
- `HOST`: `127.0.0.1` by default. A non-loopback bind forces authentication on.
- `PORT`: `8000` by default, overridable.
- `AUTHENTICATION_PASSWORD`: set in `$SOT_STATE_DIR/notediscovery.env` or the environment when authentication is
  enabled. The runner creates a random `AUTHENTICATION_SECRET_KEY` in that state env file if none is set.
- `NOTEDISCOVERY_PYTHON`: Python interpreter (default `python3`); used when running outside Nix.
- `NOTEDISCOVERY_SRC`: NoteDiscovery source directory (containing `backend/`, `frontend/`, `themes/`, `locales/`);
  used when running outside Nix.
- `MCP_ENABLED`: enable MCP over Streamable HTTP at `/mcp` (default `false`).

## Authentication

Upstream NoteDiscovery ships with authentication disabled and a default password of `admin`; the SOT runner replaces
that default with authentication disabled on loopback and forced on for other bind addresses. For an authenticated
deployment, set `AUTHENTICATION_PASSWORD` in the state env file or environment; the session secret is stored in the
state env file, never in the repository or Nix store. The password gates the browser, not Git.

## Templates and Git history

Owners of existing external vaults should follow [Migrate an Existing Vault](vault-migration.md) before validating
against the new layout.

In the folder tree, choose the `memory` folder as the target before selecting **New from Template** and the entry type.
Notes created at the public root do not meet the vault layout and must be moved into `memory/` before validation.
The templates in `library/public/_templates/` supply public,
draft frontmatter and use the note name as the title. Avoid quotes and colons in titles: upstream substitutes the name
without YAML escaping. The timestamp-based ID can collide when two notes of the same type are created in one second;
choose a distinct ID when necessary. Update `modified` when editing outside the commit helper.

The creation dialog has one name field: the name is both the title and filename. UI-created files in
`library/public/memory/` may therefore contain spaces and capitals; the slug convention applies to entries created by
agents and tools.

The validator skips `_templates/` directories under `library/public/`; generated notes are validated normally. To review
and commit changes, run `.vault-commit --dry-run`, then `.vault-commit`. The helper validates the
whole vault first, previews rumdl fixes on the changed notes, updates their `modified` dates, validates again, and
commits only those notes. The dry run lists notes rumdl would reformat. The helper stops if rumdl would change content
beyond whitespace or table alignment. It excludes templates, ignored files, non-Markdown files, and deletions; handle
those changes separately. Existing staged changes outside the selected notes stay staged. NoteDiscovery itself does not
commit to Git.

The helper warns about deleted or renamed public notes. While any are present, it also skips untracked public notes:
Git may report an unstaged rename as a deletion and a separate untracked file.
To include those changes, review `build/vault-commit.sh --dry-run --include-moves`, then run
`build/vault-commit.sh --include-moves`. The opt-in also includes untracked public notes, validates the vault before
and after formatting, and preserves `modified` for pure renames. Template moves or deletions and renames crossing the
public boundary require manual handling.

## Verification

- Confirm the configuration's `notes_dir` is exactly `library/public/`.
- Confirm the state directory is writable and outside `library/`.
- Build with `nix build .#notediscovery`, then start with `nix run .#notediscovery` and confirm `/health` responds.
- Confirm `build/validate-vault.sh` passes, so no `internal` entry is misplaced in `public/`.

Notes created without a template need SOT frontmatter before they can pass the vault validator.
