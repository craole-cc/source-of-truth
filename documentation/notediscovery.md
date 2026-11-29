# NoteDiscovery

## Purpose

NoteDiscovery is the human-facing web UI for the vault. It mounts `library/public/` and provides the browser entry
point for non-technical collaborators. It is not the vault and does not own data.

## Deployment boundary

- Mount `library/public/` only; never mount `library/` or the repository root.
- Keep configuration outside the vault in a state directory, such as `~/.local/state/sot/notediscovery/` or the path
  provided by `SOT_STATE_DIR`. This keeps runtime files out of the canonical store.
- Do not read `private/` or `entries/`, or write outside `public/`. The NoteDiscovery password gates the web UI only;
  repository access is a separate plane.

## How it runs (flake-first)

NoteDiscovery is not in nixpkgs and has no official flake. SOT pins GitHub release tag `v0.36.0` and builds it from
source with nixpkgs Python 3.12 packages. The flake exposes `packages.notediscovery` and `apps.notediscovery`; the
runner starts `uvicorn backend.main:app` and points it at a generated configuration file in the state directory. The
runner does not use upstream `run.py`, which creates writable directories relative to its working directory. Docker is
not required or supported by this repository.

The runtime requirements and `uvicorn[standard]` extras are available in nixpkgs and satisfy the upstream
`pyproject.toml` version ranges. Nixpkgs versions differ from some exact versions in upstream `requirements.txt`.

The upstream application normally finds `config.yaml` relative to its installed source. The flake package adds a
`NOTEDISCOVERY_CONFIG` override so the runner can use its state-directory configuration without writing to the Nix
store.

### Running outside Nix

The runner script `scripts/notediscovery.sh` is self-contained and can be executed against a git checkout plus a
uv-managed virtual environment, without Nix. Set the following environment variables:

- `PRJ_ROOT`: repository root (as usual, sourced via `scripts/env.sh`)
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
scripts/notediscovery.sh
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

## Verification

- Confirm the configuration's `notes_dir` is exactly `library/public/`.
- Confirm the state directory is writable and outside `library/`.
- Build with `nix build .#notediscovery`, then start with `nix run .#notediscovery` and confirm `/health` responds.
- Confirm `scripts/validate-vault.sh` passes, so no `internal` entry is misplaced in `public/`.

## Open questions

- Source distribution is resolved: the flake pins the GitHub release tag `v0.36.0`.
- Notes created through NoteDiscovery do not receive the SOT schema frontmatter and would fail the vault validator.
  Choose a UI note template, a validator skip rule, or a path outside the validated vault before relying on UI-created
  notes.
