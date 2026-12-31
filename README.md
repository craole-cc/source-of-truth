# SOT: Source of Truth

A Git-backed shared memory for humans and AI agents, growing into a durable home for rules, skills, tasks, and sessions.

Plain Markdown files with YAML frontmatter are the canonical store. Everything else (search indexes, web interfaces,
agent connections) is derived from those files and can be replaced. The long-term goal is a service you run on your own
server, where every agent and system you use reads shared memory, follows the same rules, uses the same skills, and
picks up tasks, with you curating what becomes canonical.

## Design Principles

- **Files are authoritative.** Plain Markdown on disk is the source of truth.
- **Git provides history.** Every change is a commit; Git is the audit log and the undo.
- **Visibility is the boundary.** The vault is split into `public`, `internal`, and `private`. Whatever is in `public`
  is safe to share; a public entry may point to a private one but never contain it.
- **Tools are replaceable.** Interfaces, indexes, and integrations are derived from the files.
- **Humans stay in control.** Agents propose changes; they do not rewrite the vault directly.
- **Rules are enforced, not just stated.** Standing style rules are delivered to agents automatically and, where
  possible, checked by the formatter, linter, or validator at no token cost.
- **No secrets in the vault.** A skill may name secret identifiers; the current broker only retrieves skill source.
  Runtime secret resolution is not implemented. See the [skill secret handoff contract](notes/internal/docs/skills.md).
- **Operational state stays out of the vault.** Tasks and sessions live in a separate store and reach the vault only
  as reviewed, promoted entries.
- **Every move is checkpointed.** Tasks record intent before each action and the outcome after it, so a crash resumes at
  the first unfinished step without losing or repeating work. The runner writes checkpoints, never the model.
- **Portable by default.** Every milestone must pass from a fresh clone, with machine-specific values kept in
  configuration.
- **Start simple.** Clone the base and adapt it to your team and tools.

## What It Is Becoming

| Concern | Holds | Shape | Status |
|---------|-------|-------|--------|
| Memory | Facts, decisions, procedures, projects, people, preferences | Markdown in Git, curated | Built |
| Rules | Standing constraints scoped by language or path | Markdown in Git | Planned (first) |
| Skills | Things an agent does when relevant, such as checking email | Markdown in Git | Planned |
| Tasks | Units of work with status, owner, dependencies, and a checkpoint per step | Durable queue | Planned |
| Sessions | One agent's run: prompts, tool calls, results | Append-only event log | Planned |

A rule is always in force for its scope; a skill is fetched on demand. A task owns its checkpoints, and a session is
the transcript of who ran what. A project is a vault entry that tasks point to by slug. A later layer for defining
agents, coordinating swarms, and hosting harnesses is planned on top. See the [roadmap](ROADMAP.md).

## Architecture

| Layer | Component | Status |
|-------|-----------|--------|
| Canonical store | Markdown with YAML frontmatter, validated by schema | Built; being re-verified |
| History and backup | Git and a private remote | Built |
| Agent read access | Basic Memory over MCP, read-only mirror, local broker | Built; client acceptance in progress |
| Human interface | NoteDiscovery for public notes, Topcoat web landing page | Built; collaborator trial pending |
| Rules and skills | New entry types, visibility-first layout, broker area filter | Planned (Phase 5) |
| Vault provisioning | Guided local, clone, GitHub, GitLab, and Google Drive synced-folder setup | Implemented; external-root checks passed, see [baseline](notes/internal/docs/baseline.md) |
| Checkpoint layer | Write-ahead step records, idempotency keys, approvals | Planned (Phase 7) |
| Agent write path | Proposals on a branch, human review and merge | Planned (Phase 8) |
| Operational store | Tasks and sessions database outside the vault | Planned (Phase 9) |
| Durable runner | Worker protocol, leases, triggers, budgets | Planned (Phase 10) |
| Observability and tools | Run views, cost, tool registry | Planned (Phase 11) |
| Server deployment | NixOS module, per-agent credentials, backup and restore | Planned (Phase 12) |
| Publishing | Share `public/`; one-way publish to Google Docs | Planned (Phase 13) |
| Own models, swarms, harnesses | Models and agents as managed workers | Future |

The public homepage introduces the vault, access boundaries, workflow, and current project status. It links to the
developer guide and presentation; Public Notes appears when configured, while Vault Search is available only in the
local app session. The homepage serves its Fraunces, Inter, Lilex, and Plus Jakarta Sans font subsets locally from
`assets/fonts/`; their SIL Open Font License texts are included beside the files.

## Project Structure

Current layout:

```text
source-of-truth/          # repository root: tooling, docs, scripts
├── notes/              # sample vault and default when no external vault is selected
│   ├── public/           # shared interfaces (entries must be visibility: public)
│   ├── internal/         # repository users and agents (visibility: internal)
│   └── private/          # never exposed to shared interfaces (visibility: private)
├── documentation/        # Typst/PDF presentation outputs
├── build/                # flake modules and POSIX sh runners (check, validate, serve, commit, ...)
├── docker/               # Dockerfile and container entrypoint (compose.yaml stays at the root)
├── configuration/        # shared config crate (vault root, toolchain, app metadata)
├── controller/engine/           # web, NoteDiscovery, and agent broker lifecycle
├── interfaces/           # command-line entry point and web interface
└── macros/               # shared Rust macros
```

Vault layout: folders are organization only; the `visibility` flag is the access rule. Rules and skills are both
supported.

```text
<vault>/
├── public/               # everything here is safe to publish
│   ├── memory/           # decisions, facts, people, preferences, procedures, projects
│   ├── rules/            # common, rust, nix, shell
│   ├── skills/
│   └── _templates/
├── internal/             # same shape
└── private/              # same shape
```

## Quick Start

1. Clone this repository.
2. Enter the development shell (see [Development](#development)).
3. Accept the development shell's prompt to start the app headlessly. Run `.serve` to open it in a browser. Vault Search
   prepares a snapshot of the committed vault in the background.
4. Use **Vault Search** to configure or set up the selected Git vault, then add or edit notes in its `public/` tree.
   Run `build/vault-commit.sh` from this checkout to validate and commit changed public notes in the selected vault.
5. Connect agent tools using [Agent Access](notes/internal/docs/agent-access.md).

Guided setup in the terminal and the missing-vault web flow can initialize a local Git vault, clone a repository,
create a private GitHub or GitLab repository, or place the vault in a Google Drive synced folder. The vault stays
on the machine: after setup the local app commits changes in the vault's `public/`, `internal/`, and `private/`
trees and pushes them to the configured Git remote (retrying with backoff, and stopping instead of merging when
the remote has moved); a Drive vault is carried by Drive itself, with no Git remote. Set
`GITHUB_TOKEN` for GitHub or `GITLAB_TOKEN` (or `GITLAB_PRIVATE_TOKEN`) for GitLab. GitLab accepts OAuth and access
tokens with the `api` scope and project-creation permission through the `Authorization: Bearer` header. An existing
local Git vault can be selected through configuration or `SOT_VAULT_ROOT`; the app and validation/mirror helpers resolve
the vault directory separately from its Git root. Hosted GitHub and GitLab setup, and the Phase 6 external-root checks,
have passed; evidence is in [the baseline](notes/internal/docs/baseline.md).

Run `cargo run -p xtask --bin validate-vault` to validate the selected vault. It follows the app's configuration and
`APP_VAULT_ROOT` precedence; use `--config FILE` for an explicit configuration or `--vault-root PATH` to validate
a specific directory directly. `build/vault-commit.sh` validates and commits changed public notes from that vault's own
Git repository; it never pushes. With no external selection, the checkout's `notes/` is the default vault and the
fixture used by the repository's tests.
The validator runs fully in-process in Rust; the legacy Python bundle helper is retained only as the differential test
oracle until its Phase 3 retirement. The companion-body check runs in-process as well.

### Docker

The Docker workflow is experimental: image startup, private access, Vault Search, and persistence still need
end-to-end verification. A collaborator can try it with Docker Engine and the Compose plugin on Linux:

```sh
docker compose up --build
```

The Dockerfile and entrypoint live in `docker/`; `compose.yaml` stays at the repository root so the commands below
need no `-f` flags and the named volumes keep their project prefix.

#### Host Prerequisites

Vault Search runs Basic Memory inside Bubblewrap and requires the host to provide:

- **Kernel user namespaces:** `kernel.unprivileged_userns_clone=1` (Linux). On most distributions this is the default;
  if disabled, enable it with `sysctl -w kernel.unprivileged_userns_clone=1` or the distribution's equivalent.
- **FUSE device:** `/dev/fuse` must exist and be accessible on the host. Only the opt-in `app-bubblewrap`
  service (see [Compose Configuration](#compose-configuration)) mounts it into the container; the standard service
  does not.
- **Subuid/Subgid mappings (rootless):** When running rootless Docker or Podman, the user needs subordinate UID/GID
  ranges in `/etc/subuid` and `/etc/subgid` (typically 65536 entries starting at a high UID). Without them,
  Bubblewrap user namespace isolation cannot start.
- **Docker Desktop / Windows / macOS:** Vault Search is **unavailable** on Docker Desktop, Windows, and macOS because
  the required nested user namespace and mount operations are not supported. The public Notes interface on port 4261
  may still work; Vault Search will report isolation unavailable.

#### Compose Configuration

`compose.yaml` defines two alternative app services that share one build, the same ports, and the same volumes:

- `app` is the standard, unprivileged service and the default.
- `app-bubblewrap` is opt-in, behind the `bubblewrap` profile, and adds the privileges Bubblewrap may need.

Each app has two accompanying `socat` forwarders. The app uses an isolated Docker network; the forwarders expose
its loopback listeners through host-loopback port mappings. Start the app and its two forwarders together.

Both services publish the app listeners only on host loopback:

- `http://127.0.0.1:4261/` is the intended public Notes-facing address.
- `http://127.0.0.1:4262/` is the intended private, authenticated Vault Search address.

At startup the container is intended to print a one-use private bootstrap URL for port `4262`. Open that URL once in
a browser. The URL expires after use or 90 seconds. Ordinary Docker port publishing alone is not sufficient to reach
the private session because SOT normally uses an additional randomized loopback host; Docker mode explicitly opts in to
`127.0.0.1:4262` and retains the one-use bootstrap and cookie checks. Container-to-host access is not yet verified.

Vault data is stored in the `app-vault` named volume at `/notes`; mirror/index state is stored in
`app-state` at `/state`; model cache is stored in `app-models` at `/opt/app/models`. The first
start copies the repository's sample vault into `/notes` and initializes a private Git repository. Later
container replacements preserve all three named volumes:

```sh
docker compose down
docker compose up --build
```

Do not use `docker compose down -v`; that deletes the vault, index, and model volumes. Back up the vault volume with
the standard Docker volume tools or commit and back up the Git vault at `/notes` before replacement.

On Linux, first try the standard service. If the runtime denies Bubblewrap user namespaces or mount operations,
use the Bubblewrap profile (which requires the host prerequisites above). Name the service explicitly:

```sh
docker compose --profile bubblewrap up --build app-bubblewrap app-bubblewrap-public-forward app-bubblewrap-private-forward
```

Compose commands only see services in active profiles, so manage the privileged service with the profile too:

```sh
docker compose --profile bubblewrap ps
docker compose --profile bubblewrap down
```

Setting `COMPOSE_PROFILES=bubblewrap` in the environment has the same effect for every command.

The Bubblewrap service adds capabilities (`SYS_ADMIN`, `DAC_OVERRIDE`, `SYS_RESOURCE`, `NET_ADMIN`), disables Docker's
seccomp and AppArmor profiles, and adds the `/dev/fuse` device. Its network is isolated from the host network, so
`NET_ADMIN` applies within the container network namespace. It is an explicit, broader isolation tradeoff and is not
recommended on untrusted or shared hosts. Rootless Docker, Docker Desktop, Windows, and macOS may not support the
required nested namespace and mount operations; in that case public browser access may work, but Vault Search is
expected to report isolation unavailable rather than silently disable it. Docker Engine or daemon access is required for
all container checks.

For owner access through Caddy, import `docker/Caddyfile.private` into the host's Caddyfile. It listens only on
`127.0.0.1:4263` and proxies the authenticated owner session on `127.0.0.1:4262`. For a remote owner, forward port
4263 over SSH and open the one-use bootstrap path printed by the container at `http://127.0.0.1:4263`. Keep the
listener on loopback; it is intended for local or SSH-tunneled access, not direct internet exposure.

Do not run both services at the same time: they publish the same ports and mount the same volumes. Because the volumes
are shared, data carries over when you switch from one service to the other.

#### Collaborator Verification

Use a fresh clone and the sample vault for this trial. First confirm that Docker and Compose work:

```sh
docker info
docker run --rm hello-world
docker compose version
```

Run `docker compose up --build` from the repository and leave it running. Record the first failure, if any:

1. Confirm the image builds and the service stays running. Open `http://127.0.0.1:4261/` in a browser.
2. Open the one-use private URL printed in the logs within 90 seconds. The private listener binds to loopback inside
   the container, so access through Docker port publishing needs verification. Treat the URL as a credential; remove
   it from any shared logs.
3. In Vault Search, wait for indexing and search for a sample entry. Record any Bubblewrap or indexing error.
4. Edit a disposable sample note. Stop the service with Ctrl+C, run `docker compose down`, then
   `docker compose up`. Confirm that the edit remains after the container is recreated.
5. Stop the service and run `docker compose ps` to confirm it has stopped. Do not use `down -v`: it deletes the volumes.

If you ran the Bubblewrap service instead, add `--profile bubblewrap` to the `down` and `ps` commands above so Compose
can see it.

Try the standard service first. The privileged `source-of-truth-bubblewrap` profile is a separate security tradeoff;
report whether the standard configuration works before considering it. Share the failing step, Docker and host
details, and redacted error output with the project maintainer. A successful trial establishes behavior only for that
configuration.

## Development

Install Nix with flakes enabled, then run `nix develop`. With direnv installed, run `direnv allow` to load the same
shell and generate project shortcuts. Run `.help` (or `sot-help`) to see the project, toolchain, and available commands.
From the checkout root, shell entry checks for an existing app and otherwise offers to start it in the background,
seeding its model cache from the pinned Nix package. Indexing can continue after the listeners start; check the startup
log or open Vault Search for its status.
Noninteractive shell entry starts it automatically. Set `PRJ_DEV_SERVE=0` before entering the shell to skip startup. If
startup fails, run `.serve` to diagnose the problem or finish vault setup. A selected vault and client connections are
never changed automatically. On Linux, the shell uses the host Bubblewrap if the pinned copy cannot create a namespace
and the host copy can; set `PRJ_BWRAP` to select a Bubblewrap executable explicitly. Rust and its components are pinned
in `Cargo.toml`; update that metadata and `flake.lock` together when changing the toolchain. Coding rules for
contributors and agents are in the vault at
[notes/public/rules/rust/](notes/public/rules/rust/) and were moved
there from `documentation/rules/` in Phase 5.

### Checks and tests

| Command | What it does |
|---------|--------------|
| `.check` | Tests, lint, and formatting checks, including Markdown with rumdl |
| `.test` | Regression suites (use local ports; separate from `nix flake check`) |
| `.test --rust` | Workspace tests |
| `.test --all` | Both; add `--watch` to rerun on source changes |
| `build/toolchain.sh describe` | Show the selected toolchain |
| `build/toolchain.sh check` | Check the active compiler and components |

`cargo run -p xtask --bin validate-vault` enforces the entry schema on every Markdown file under the selected vault.
With no external selection, `build/check.sh` validates the repository's sample vault and prints `vault: N entries valid`
on success. The schema is in
[notes/internal/docs/schema.md](notes/internal/docs/schema.md).

For the Rust item-placement check and its limits around binary `main` orchestration, see
[notes/internal/docs/rust-entry-points.md](notes/internal/docs/rust-entry-points.md). Run
`tests/check-rust-entry-points.sh` to exercise its synthetic binary and module fixtures.

### Running the app

| Command | What it does |
|---------|--------------|
| `.serve` (or `sot-serve`) | Start or restart the local app; opens a browser only on first use |
| `.serve --browser` | Deliberately open another tab |
| `.serve --headless` | Serve the public app without opening a browser |
| `.serve --headless --detach` | Start in the background and print the log path |
| `.serve --stop` | Stop the app |
| `.watch`, `.dev` | Restart the app when source files change (`.watch --headless` for the public app) |
| `.run` | Run the app (`--watch` enables watching) |

The app serves at `http://127.0.0.1:4261`. If that port is busy, the launcher chooses the next available port and prints
its URL; set `PORT` to require a specific one. After a rebuild, an existing tab can reload at the printed Local address.
You can also open `app.desktop` from your Linux file manager.

- Choose **Vault Search** in the browser,
- use **Refresh index** after committing changes.

Runtime and storage details are in
[Agent Access](notes/internal/docs/agent-access.md#vault-search-in-the-app).

### Configuration

- `SOT_VAULT_ROOT`: vault location override. Without it, configuration selects the configured vault or defaults to
  this checkout's `notes/`.
- `PORT`: require a specific port.
- `SOT_NOTES_URL`: use another notes URL, or set it empty to hide the link.
- `NOTEDISCOVERY_SRC`, `NOTEDISCOVERY_PYTHON`: NoteDiscovery installation and Python environment. The Nix shell
  supplies both; outside it, set them yourself. The launcher currently accepts loopback `HOST` values for NoteDiscovery.
- `TAILWIND_CLI`: Tailwind CLI for the stylesheet build. The Nix shell supplies it; otherwise the build uses
  `tailwindcss` on `PATH`, and Topcoat downloads a checksum-verified default if neither exists.
- `PRJ_SCRIPTS` (alias `PRJ_BUILDIR`): the scripts directory. `PRJ_SCRIPTS` wins if both are set.

By default the unified application also starts NoteDiscovery for the public notes link and stops it when the web
server stops. An existing NoteDiscovery instance stays running. Page content and CSS live in `interfaces/web/shared`;
the Topcoat adapter is in `interfaces/web/topcoat`. See [NoteDiscovery](notes/internal/docs/notediscovery.md) for the
outside-Nix runtime.

### Other shortcuts

`.fmt`, `.lint`, `.fix`, `.clean --cargo`, `.status`, `.init`, and `.dump` (prints tracked source files, excluding the
vault). `.commit MESSAGE` stages all changes, commits, and pushes; `.mark MESSAGE` does the same only when the tree is
dirty. Formatting and fixes never create commits automatically. Run `.help` for the full list.

## Status

**Early-stage, in active development.** The canonical store, schema validation, read-only agent access, and the human
editing interface exist. The owner has prioritized Phase 6 vault-root decoupling; Phase 5 rules and skills are paused
until that work is complete. The checkpoint layer, agent write path, task and session store, durable runner, and server
deployment follow. See the [roadmap](ROADMAP.md).

## License

[MIT](LICENSE)
