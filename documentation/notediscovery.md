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

NoteDiscovery is not in nixpkgs and has no official flake. SOT provides it through the project flake, which builds the
application from source; its runner uses a configuration file with `notes_dir` set to `library/public/` and
`plugins_dir` and other state paths outside the vault. Docker is not required. Docker remains an option for people who
prefer it, but it is not the supported path in this repository. This document records the approach and its
constraints; implementation is a later step.

## Configuration surface

- `notes_dir`: absolute path to `library/public/`, resolved from `PRJ_ROOT`.
- `plugins_dir`: path under the state directory, outside `library/`.
- `authentication.enabled`: `true` for any deployment beyond localhost.
- `authentication.password` and `authentication.secret_key`: set through the environment or state-directory
  configuration; never commit them to the repository.
- `PORT`: `8000` by default, overridable.

## Authentication

NoteDiscovery ships with authentication disabled and a default password of `admin`. Enable authentication before
exposing the UI beyond localhost; the password gates the browser, not Git.

## Verification

- Confirm the configuration's `notes_dir` is exactly `library/public/`.
- Confirm the state directory is writable and outside `library/`.
- Confirm `scripts/validate-vault.sh` passes, so no `internal` entry is misplaced in `public/`.

## Open questions

- It is unclear whether NoteDiscovery publishes releases to PyPI. The available project metadata suggests it may be
  installable, but the release channel is unresolved; confirm this before choosing the project's source retrieval
  method.
