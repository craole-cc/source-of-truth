---
id: fact-agent-access
type: fact
title: Agent Access
created: 2026-12-15
modified: 2026-12-15
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [documentation]
---

# Agent Access

This document records the Basic Memory indexing trials, fixture-only client examples, vault visibility, and observed
write conflicts. Serve Agent Access from a prepared, read-only mirror. Keep the canonical `library/` tree outside the
Basic Memory project.

## Read-Only Indexing Trial

Basic Memory 1.0.0 was run over stdio against a copy of the six example entries. The trial configured its project, home,
database, and logs as follows:

| Item | Trial path or setting |
|------|-----------------------|
| Fixture vault | `/tmp/sot-bm-fixture/vault` |
| Basic Memory configuration and index state | `BASIC_MEMORY_CONFIG_DIR=/tmp/sot-bm-fixture/state` |
| Process home | `HOME=/tmp/sot-bm-fixture/home` |
| Vault permissions | Directories `0555`; files `0444` |

Project discovery observed all six entries, but indexed zero and failed all six. The server tried to create a sibling
temporary file while adding its canonical permalink; the read-only fixture rejected that write with `EACCES`. Setting
`ensure_frontmatter_on_sync=false` produced the same result. Afterward, `sha256sum` and `cmp` confirmed that all six
fixture Markdown files remained byte-for-byte identical. An initialized stdio session and searches also returned zero
entries. This does not verify indexing; it verifies only that the failed trial left the fixture unchanged and that its
configured state paths were outside the fixture.

An empty scratch project was also tested for diagnosis. The sandbox blocked its socketpair send with `EPERM`; a
temporary timer shim in `/tmp/sot-loop-probe` was used to continue diagnosis. That shim is diagnostic evidence only and
is not a production recommendation.

## Read-Only Mirror Verification

Basic Memory writes a canonical permalink when an entry lacks one. To preserve the source Markdown, prepare a disposable
mirror while it is writable, then give the prepared copy to a separate read-only server. The six original entries were
exported from Git and indexed in a writable mirror first. Basic Memory 1.0.0 added its permalinks to the copy. A second
configuration then indexed that mirror from an empty database with the same project name and read-only file permissions.
The second index reported six indexed entries and zero failures. A stdio client found all six, and checksums confirmed
the prepared mirror's files were unchanged. Configuration, databases, caches, temporary files, and process homes for the
trial lived outside the mirror. The canonical vault did not change.

The [Basic Memory configuration reference](https://docs.basicmemory.com/reference/configuration) documents the required
permalink behavior. Use a separate disposable writable fixture for write tests.

## Vault Search in the App

Open the local app and choose **Vault Search**. Startup prepares a snapshot of the committed `library/` in the
background. Search also includes new and modified Markdown files from the working copy, so notes added by an agent are
available before committing. The app reuses one sandboxed MCP session for the active index. Entry views read the current
working file. Use **Refresh index** after committing changes. The app keeps a private mirror and index for each checkout
under `$XDG_STATE_HOME/sot/vault/` or `~/.local/state/sot/vault/`. Set `SOT_VAULT_STATE_DIR` to use a dedicated
directory outside the checkout. Vault Search uses a separate local browser session from public Notes.

Choose **Edit** on an entry to change its Markdown body. **Save** updates the working file and preserves its
frontmatter. If the file changed after you opened it, the editor keeps your submitted text and reports the conflict.

### Start at desktop sign-in

On Linux with a per-user systemd manager, enable optional startup from **Connect an app** or run
`.serve --service enable`. This installs a user unit for this checkout and starts Vault Search quietly when the next
desktop session begins. It uses the checkout's locked Nix development environment and does not open a browser. Use
`.serve --service status` to check the unit and `.serve --service disable` to turn off future sign-in startup. Disabling
does not stop an app that is already running; it stops with the desktop session as usual. A unit is scoped to its
checkout and starts only with `graphical-session.target`.

The service status command can return JSON for app integration:

```sh
.serve --service status --json
```

It reports `supported`, `installed`, `enabled`, `active`, and the generated systemd `unit` name. `enabled` indicates
desktop sign-in startup; `active` indicates that systemd is currently running the unit. Enabling from an open app
affects the next desktop sign-in, so it does not interrupt the current browser session.

The local app uses `xdg-open` on Linux. Vault Search needs Git, Bubblewrap, and an installed Basic Memory executable.
The app can resolve `basic-memory` from `PATH` or `~/.local/bin`, and `SOT_BASIC_MEMORY` can provide an absolute path.
The first build may download the embedding model. Set `PRJ_MODEL_CACHE_SEED` to an existing model cache to prepare
the mirror offline.

### Connect an app

Open **Connect an app** from the private Vault Search page. The page shows each installed client's user-level
configuration path and current state. Select **Connect** on a client, review the private-vault access grant, and accept
it to install the read-only MCP connection. Codex and Pi are merged into their documented user-level config files;
Hermes uses its native CLI. VS Code Copilot Global uses its account-level `mcp-config.json` file, separate from VS
Code's editor-managed MCP profile. File-based updates merge only the named server entry and write atomically while
keeping other settings. **Disconnect** removes only the connection managed by this page.

The page checks each configuration before changing it. If that server name already belongs to another command, the
page reports the conflict and leaves the configuration alone; it also hides the setup snippet to avoid suggesting an
overwrite. Review and rename or remove the conflicting entry yourself before connecting. Invalid JSON or TOML and
symlink configuration files are not changed. When a client CLI is unavailable and there is no conflict, use the
displayed snippet and merge only its server entry into the listed user-level configuration file; keep other entries.
File-based installers recheck that the configuration bytes still match the version they read immediately before the
atomic replace. A separate process can still write in the very small interval between that recheck and replacement;
these client formats provide no shared locking protocol, so avoid editing the same config concurrently with Connect.
Hermes removal rechecks the exact command and arguments immediately before invoking its CLI, but an external edit can
still race with that CLI operation.
The VS Code settings link opens the MCP Servers section for manual setup. Use **Verify connection** to exercise MCP
initialization, tool discovery, and search through the same
launcher; when the probe finds a matching entry, verification also reads it.

The stable launcher lives in the owner-only vault state directory. It requires Python 3 on `PATH` and connects to a
short, owner-only Unix socket path under `/tmp`, derived from that state directory so the path remains stable if the
app's temporary directory changes between restarts. The owner-vault broker exposes `bm_search`, `bm_read`,
`rules_select`, `skills_select`, and `owner_skills_select` as read-only tools. The owner-only
`owner_skills_select` lists active standalone skills from one selected `internal` or `private` visibility level.
Read a returned path with `bm_read exact_source=true` and the selection's `expected_snapshot_commit`. This route is not
exposed or authorized by the separate public broker. Owner-vault connections still run under the owning user's
identity and do not provide per-agent isolation. The broker also serves the snapshot-pinned SEP-2640 methods
`skills/list`, `skills/get`,
`resources/list`, and `resources/read` for active public skills, including validated bundles and a generated resource
view for legacy standalone skills. Skill manifest delivery runs the adjacent Python selectors and bundle validator, so
Python 3 on `PATH` is required for those methods as well. Its stdio launcher stays stable while the app swaps the active
mirror during **Refresh index**. Existing client processes send each request through the broker, so they use the
refreshed snapshot without a client restart. If the app restarts, clients can reconnect through the same launcher path
while the broker starts again. The default path is `$XDG_STATE_HOME/sot/vault/<checkout-id>/mcp-client` or
`~/.local/state/sot/vault/<checkout-id>/mcp-client`; `SOT_VAULT_STATE_DIR` selects a dedicated state directory.

This stable-launcher lifecycle applies to the broker installed by **Connect an app**. The standalone
`build/agent-mirror.sh` workflow below creates a separate launcher for one frozen snapshot; refreshing that standalone
mirror means preparing a new snapshot and updating the client's launcher path. These are separate connection modes.

`bm_read` keeps its normal Basic Memory response by default. Pass `exact_source: true` with an `identifier` path
returned by `bm_search` or a selection tool to read an original UTF-8 entry from the current archived snapshot. This
mode is limited to Markdown files under `public/rules/`, `internal/rules/`, `private/rules/`, or skill paths returned
by the matching public or owner skill selector. Public skill reads must pass the `expected_snapshot_commit` returned
by `skills_select`; internal and private skill reads must pass the commit returned by
`owner_skills_select`. Rule reads retain their existing optional pin behavior. Its `content` text preserves the
source bytes, including frontmatter formatting and line endings; `structuredContent` supplies
`snapshot_commit` and `source_sha256` so clients can identify the exact version and verify the returned bytes. The
broker rejects symlinks and limits entries to 2,000,000 bytes. The mirror helper extracts a second copy from the same
pinned Git archive into `source/library/`; Basic Memory indexes its separate `mirror/library/` copy, which it may
normalize during preparation. The pristine source copy is read-only mounted during preparation and remains separate from
the index. Snapshots created before this copy was added do not support `exact_source`; the broker fails closed for those
snapshots, while ordinary `bm_read` remains available. File permissions are an accidental-write guard, not a security
boundary against the owning user or root. The snapshot commit identifies the Git version but does not make the archived
source tree immutable against another process running as the same user. Exact-source reads report the hash of the bytes
read. Skill resource reads rebuild the manifest from the active tree, and the client must verify each returned resource
against the digest in its previously received manifest. A same-user mutation can produce different bytes under the same
commit URI; the within-request digest check only detects a change between that request's manifest pass and its file
read. Protecting against same-user mutation requires immutable snapshot storage, which this broker does not provide.
During refresh, the launcher pointer switches atomically before the active
Basic Memory session is replaced. The exact-source result identifies its archived source snapshot. `bm_search` does not
currently return a snapshot commit. For rules, `rules_select` returns summaries and paths from the pristine archived
source tree with a `snapshot_commit`; pass that commit as `expected_snapshot_commit` to `bm_read` with
`exact_source: true`. The read fails if refresh changed the active snapshot, so the client can select again. Selection
requires an explicit project slug, applies language, path, task, and project scopes together, scans only `rules/`
directories, and returns summaries without rule bodies. It is capped at 50 results and fails closed when more rules
match. The owner selector runs through the shared Rust selector library, so it works when `VaultService` is embedded by
another host. A dedicated worker waits up to five seconds for selection, permits one worker at a time, and fails closed
on a busy worker, a timeout, malformed active metadata, or an unsafe rule tree. The five-second wait does not include
time spent waiting for the broker session lock or reading the snapshot commit. Each scan is capped at
2,048 entries, frontmatter reads at 65,536 bytes per file, matching work at a fixed budget, results at 51 before the
50-result limit is enforced, and serialized summaries at 128,000 bytes. A worker that times out can finish its already
bounded scan in the background; its result is discarded. A filesystem call that never returns can hold the worker gate
indefinitely and leave further rule selection unavailable in that process. Public session preparation still uses the
legacy Python catalog helper; the owner selector change does not remove that dependency. Ordinary `bm_search` results
and non-exact reads remain unpinned and can span refreshes.

`skills_select` accepts no arguments to list, or an optional exact `id` to select one active standalone skill under
`public/skills/`. Its results include the snapshot commit; pass that value to `bm_read` with `exact_source: true` to
fetch a returned skill's original Markdown. The selector omits skill bodies and companion references. Both listing and
filtered selection scan bounded top-level standalone entries and validate their delivery metadata before returning.
Malformed active entries fail closed; inactive entries skip active-only validation and bundle directories are not
scanned. Filtered selection fails on duplicate matching active IDs; listing retains its existing duplicate behavior.
Listing returns at most 50 entries and fails closed if its summary response exceeds its byte limit. Exact-ID selection
can return one result when the tree has more than 50 active skills. An exact-source read validates the same full tree
while selecting by the returned relative path, so it remains bounded when the tree has more than 50 active skills and
rejects duplicate IDs matching the selected path. Draft and deprecated skills are not listed or readable through
exact-source mode.

The owner-vault-only `owner_skills_select` requires one `visibility` value (`internal` or `private`) and accepts
an optional exact `id`. It lists active standalone entries only from that visibility's `skills/` directory. Exact
reads reselect the returned path, validate the full tree and lifecycle metadata, and reject stale snapshot pins. The
public broker does not list or authorize this selector, and its exact skill reads remain limited to the public tree.
The broker still runs under the owning user's identity: existing `bm_search` and ordinary `bm_read` keep their
full-vault owner boundary. Per-agent identity and visibility authorization remain future work. Skill reads return
source only and do not resolve or inject the skill's named secrets; see [Skill Secret Handoff](skills.md) for the
current boundary and future runtime
requirements.

The always-on rules budget check resolves the selected vault with the same configuration as vault validation, sums the
UTF-8 source bytes and `o200k_base` tokens of every rule whose frontmatter says `always: true`, and fails above 2,048
bytes or 512 tokens. The repository development environment pins `tiktoken==0.12.0` and its vocabulary by SHA-256;
checks fail closed if the local vocabulary is unavailable or differs from that hash. The token count describes this
encoding only. It does not estimate framing, other tokenizers, provider-specific cache behaviour, or total prompt size.
For reference, the current 854-byte Rust core encodes to 217 tokens. Rule summaries are delivered first; fetch selected
bodies with `exact_source: true` and the matching `expected_snapshot_commit`. The exact response carries a snapshot
commit and SHA-256. Byte-identical source is necessary for prompt-cache reuse, but the broker does not prove that cache
reuse occurred. General search and non-exact reads can span snapshots, as described above.

Connect a client only if it is authorized to read all committed vault entries, including private entries. Keep its
configuration local and do not check in machine-specific launcher paths.

Codex uses `source_of_truth` under `mcp_servers` in `~/.codex/config.toml` (or `$CODEX_HOME/config.toml`). Pi uses
`source-of-truth` under `mcpServers` in `~/.pi/agent/mcp.json`. Hermes uses `source-of-truth` under `mcp_servers` in
`~/.hermes/config.yaml` (or `$HERMES_HOME/config.yaml`). VS Code Copilot Global uses `source-of-truth` under
`mcpServers` in `$COPILOT_HOME/mcp-config.json`, or `~/.copilot/mcp-config.json` when `COPILOT_HOME` is unset.

After connecting, restart or reload the client so its active session discovers the new server. Pi supports `/reload`;
Hermes supports `/reload mcp`. Disconnecting removes the saved connection, but the client may need a reload to drop an
already-running process.

### Browser verification

Chromium opened Vault Search with an empty state directory, prepared the mirror automatically, and opened “Markdown is
plain text” from `internal/facts/2026-11-28-markdown-is-plain-text.md`. An unmatched query showed the empty state.
Refresh returned to ready, and restarting the app reused the same snapshot. A missing Basic Memory executable showed a
setup failure. **Try setup again** recovered once the executable was available.

Public Notes loaded its NoteDiscovery iframe. Public and unauthenticated requests for vault search and entry bodies
returned 404. The sandbox rejected a synthetic write with a read-only filesystem error, and all 12 mirrored Markdown
checksums stayed unchanged. Every tracked vault file in the checkout used for the browser test retained its original
checksum.

The editor check used a synthetic uncommitted agent note. Chromium found it, saved its body, and found the new text in
search. A no-op save retained every byte. A simulated external edit caused a conflict and left the unsaved browser text
in the editor. Unauthenticated and public save requests returned 404. Three warm searches took 123–135 ms in this run
and reused one Basic Memory process.

## Prepare a Read-Only Mirror

Run the helper on Linux with Bubblewrap, Git, Python 3, and an installed Basic Memory executable. Choose an existing,
private output directory outside the checkout. The optional third argument seeds FastEmbed from an existing external
model cache. Without a seed, preparation may download the embedding model.

```sh
sh build/agent-mirror.sh /path/to/private/state /path/to/basic-memory /path/to/fastembed-cache
```

The helper exports `library/` from the current commit and records the commit in `snapshot.commit`. Basic Memory adds
permalinks to that copy, then builds a separate serving database from the read-only snapshot. The helper prints the
path to `serve-mcp.sh`. Configure that absolute path as your client's stdio command with an empty argument list. The
launcher selects the `sot-fixtures` project, hides the checkout, mounts the mirror read-only, and disables networking
for the Basic Memory process. The database, configuration, homes, caches, and temporary files live outside the mirror.

For a bounded public-only snapshot, pass `--public-only` before the existing arguments and run it inside the
repository's Nix development environment. This supplies the pinned `ruamel.yaml` dependency used by Markdown checks:

```sh
nix develop -c sh build/agent-mirror.sh --public-only /path/to/private/state /path/to/basic-memory /path/to/fastembed-cache
```

This archives only committed entries beneath the selected vault's `public/` directory, preserving that `public/` prefix
in both the pristine source and indexed mirror. The default remains the full selected vault. Public-only mode fails if
the committed directory is missing or contains a tracked symlink or submodule. It also rejects any effective
`export-ignore` or `export-subst` attribute on a committed public tree entry, including directories, because Git archive
would otherwise omit or rewrite source paths. The check reads versioned attributes from the pinned commit; working-tree
`.gitattributes` edits do not change the result. Repository `info/attributes` and global or system attributes remain
effective during the check, so a matching override causes the helper to refuse the archive. Git versions without
`check-attr --source` support fail closed. Untracked files are not included in either mode. State is newly isolated per
run outside the archive. An optional model-cache seed is copied separately and is trusted input; its contents are not
filtered by `--public-only` and do not form part of the vault snapshot. This is a preparation-time preflight followed by
a bounded post-extraction verification. Before Basic Memory starts, the helper checks that both the pristine source tree
and indexed mirror have exactly the public paths from the pinned commit, with matching file modes and blob bytes. This
detects an archive-time attribute change or other mismatch against the recorded commit and fails the run before
indexing. Public-only Git reads ignore replacement refs, so the recorded commit and blob IDs are resolved from their
original objects. This blob verification has limits for time, path depth, entry count, and file and total bytes. After
writable Basic Memory preparation and before building the serving index, public-only mode verifies the pristine source
against the pinned Git blobs again and checks that source and mirror have the same paths and entry types, without
symlinks, hard links, or non-regular entries. It also compares prepared non-Markdown files byte for byte against the
source, subject to per-file and total byte limits. Markdown files are read through descriptor-relative file handles,
with a 16 MiB parser limit per file, the shared total-byte budget, and the same deadline. The verifier checks typed
frontmatter, the generated permalink, the supported CRLF-to-LF and final-LF changes, and collisions in its
source-derived permalink map. This does not establish Basic Memory index uniqueness. The six sample templates with
placeholder YAML must remain byte-identical; changed templates fail. Unsupported or unclassifiable Markdown fails before
the serving index is built. These are point-in-time checks, not immutable storage: another process with the same user
access could change Git objects or either extracted tree after verification. Read-only permissions guard against
accidental writes; they do not isolate the tree from the owning user or root.

This is a standalone Basic Memory workflow only. It does not configure or constrain the app-managed broker, and it is
not an identity boundary: the same host user can still read the source vault and any supplied cache seed directly.
It does not establish a two-agent review gate or detect every secret/private reference. Automated synthetic tests of
the helper exercise archive selection and launcher arguments, not real kernel isolation. One live standalone run with
real Bubblewrap and Basic Memory verified public-only search/read and absence of synthetic private markers from its
snapshot and state; see `documentation/baseline.md`. That run does not establish every Basic Memory client integration.

Run the helper again after committing vault changes to prepare a new snapshot, then point the client to the new
launcher. This standalone launcher does not use the app-managed broker or its **Refresh index** action. Anyone with
access to the mirror or its index may read committed private entries. Keep both under your control and connect only
clients authorized to receive those entries.

## Fixture-Only Client Connections

These examples configure a local stdio server for a Basic Memory project that points to a disposable fixture. They do
not make Basic Memory read-only, and they have not been tested end-to-end in each client. Basic Memory exposes
write-capable tools; never aim these examples at the canonical vault. Use the same installed Basic Memory executable for
project registration, indexing, and every client. The recorded trial used Basic Memory 1.0.0. Replace
`/path/to/basic-memory` with the actual absolute executable path.

For each trial, create a disposable Basic Memory project named `sot-fixture` that points to a writable fixture. The
following example creates a fresh, empty fixture and registers it with state and home directories outside the fixture.

```sh
trial_dir=$(mktemp -d /tmp/sot-bm-client.XXXXXX)
mkdir -p "$trial_dir/fixture" "$trial_dir/state" "$trial_dir/home"
HOME="$trial_dir/home" \
  BASIC_MEMORY_CONFIG_DIR="$trial_dir/state" \
  /path/to/basic-memory project add sot-fixture "$trial_dir/fixture" --default --no-wait
```

Populate that fixture with synthetic notes, then index them: `--no-wait` skips the initial index. Basic Memory may
rewrite the fixture during indexing.

```sh
HOME="$trial_dir/home" \
  BASIC_MEMORY_CONFIG_DIR="$trial_dir/state" \
  /path/to/basic-memory project index sot-fixture
```

Replace `/tmp/sot-bm-client.EXAMPLE` in the client examples with the value of `$trial_dir`. Use the same version and
fixture for every client in one comparison. Before launching a server, verify that the fixture project resolves to the
disposable directory and that inherited Basic Memory routing, cache, and temporary-directory settings also point outside
the canonical vault. The following command selects the fixture project:

```sh
HOME="$trial_dir/home" \
  BASIC_MEMORY_CONFIG_DIR="$trial_dir/state" \
  /path/to/basic-memory mcp --project sot-fixture
```

### Codex Desktop and CLI

Codex desktop, CLI, and IDE extension share MCP configuration. In Codex desktop, open **Settings → MCP servers**, add a
**STDIO** server, set the command to the installed executable and arguments to `mcp --project sot-fixture`, and set
`BASIC_MEMORY_CONFIG_DIR` and `HOME` in the server environment. The CLI equivalent is:

```toml
[mcp_servers.sot-fixture]
command = "/path/to/basic-memory"
args = ["mcp", "--project", "sot-fixture"]
env = { BASIC_MEMORY_CONFIG_DIR = "/tmp/sot-bm-client.EXAMPLE/state", HOME = "/tmp/sot-bm-client.EXAMPLE/home" }
```

Put this in `~/.codex/config.toml` or a trusted project's `.codex/config.toml`. Verify with `codex mcp list` and `/mcp`.

### Claude Code

Add a local-scope stdio server and pass the trial-only environment to its subprocess:

```sh
claude mcp add sot-fixture --scope local \
  --env BASIC_MEMORY_CONFIG_DIR=/tmp/sot-bm-client.EXAMPLE/state \
  --env HOME=/tmp/sot-bm-client.EXAMPLE/home \
  -- /path/to/basic-memory mcp --project sot-fixture
claude mcp list
```

Use `/mcp` inside Claude Code to inspect its connection. Do not change this to project or user scope without reviewing
who will receive the configuration and the server's write access.

### Cursor

Add a local stdio server to `~/.cursor/mcp.json` for user scope or `.cursor/mcp.json` for project scope. Use the
disposable fixture and fresh external paths in the example:

```json
{
  "mcpServers": {
    "sot-fixture": {
      "command": "/path/to/basic-memory",
      "args": ["mcp", "--project", "sot-fixture"],
      "env": {
        "BASIC_MEMORY_CONFIG_DIR": "/tmp/sot-bm-client.EXAMPLE/state",
        "HOME": "/tmp/sot-bm-client.EXAMPLE/home"
      }
    }
  }
}
```

Cursor also supports adding the same server through **Settings → MCP**. Restart Cursor and inspect the server status
before querying the fixture.

### Hermes

In `~/.hermes/config.yaml`, configure the stdio subprocess under `mcp_servers`:

```yaml
mcp_servers:
  sot-fixture:
    command: /path/to/basic-memory
    args: [mcp, --project, sot-fixture]
    env:
      BASIC_MEMORY_CONFIG_DIR: /tmp/sot-bm-client.EXAMPLE/state
      HOME: /tmp/sot-bm-client.EXAMPLE/home
```

Start or reload Hermes and inspect the MCP server connection. Hermes tool filters can limit which discovered tools are
exposed, but filtering tools is not an operating-system write restriction.

### Pi

Pi reads user MCP servers from `~/.pi/agent/mcp.json` and trusted project servers from `.pi/mcp.json`. Add the server
under `mcpServers`:

```json
{
  "mcpServers": {
    "sot-fixture": {
      "command": "/path/to/basic-memory",
      "args": ["mcp", "--project", "sot-fixture"],
      "env": {
        "BASIC_MEMORY_CONFIG_DIR": "/tmp/sot-bm-client.EXAMPLE/state",
        "HOME": "/tmp/sot-bm-client.EXAMPLE/home"
      }
    }
  }
}
```

Run `pi mcp list` or `/mcp` to inspect the connection; run `/reload` after changing configuration in an active session.
A trusted project configuration may replace an entry with the same server name, so keep fixture names distinct from any
other server.

### Client References

- [Codex MCP connections](https://developers.openai.com/codex/mcp)
- [Claude Code MCP](https://code.claude.com/docs/en/mcp)
- [Cursor MCP](https://cursor.com/docs/mcp)
- [Hermes MCP](https://hermes-agent.nousresearch.com/docs/user-guide/features/mcp)
- [Pi MCP servers](https://docs.pi.dev/latest/mcp)
- [VS Code MCP servers](https://code.visualstudio.com/docs/agent-customization/mcp-servers)
- [Basic Memory local install and MCP setup](https://docs.basicmemory.com/local/local-install)

The client formats above follow current client documentation. They establish a way to launch the server; they do not
show that a particular client successfully connects to this trial's project or that the server's tools are read-only.

## Visibility and Access

The mirror includes the committed `library/` tree, including `private/`, internal entries, and `public/`. A Basic
Memory client connected to the mirror may retrieve entries from all three visibility levels. Repository access grants
access to all vault content. Apply the same access boundary to the mirror and its derived state.

NoteDiscovery mounts `library/public/` only. The web UI must not mount `library/` or the repository root. The schema
validator enforces that entries in `library/public/` have `visibility: public` and that publication-intended public
entries are placed there. The web UI password controls browser access; it does not change Git or agent visibility. See
[the schema visibility contract](schema.md#visibility).

## Observed Write Conflicts

Conflict behavior was tested through one Basic Memory MCP server session using synthetic entries in an isolated project.
These results describe that one session and version; they do not establish behavior across multiple server processes or
clients.

| Operation | Observed result |
|-----------|-----------------|
| Two simultaneous updates to the same entry using its expected checksum | One succeeded; the other returned `REVISION_CONFLICT`. |
| Two simultaneous creates at the same path | One succeeded; the other returned `ALREADY_EXISTS`. |
| Simultaneous writes to distinct paths | Both succeeded. |
| Simultaneous overlapping writes without an expected checksum | One succeeded; the other returned a conflict. |
| Sequential update using a stale checksum | Refused with a conflict. |
| Sequential `bm_write` with `overwrite=true` and no checksum | Succeeded and replaced the prior content. |
| Sequential `bm_edit` append with no checksum | Succeeded and preserved both additions. |

For edits, read the current content and checksum, write with that expected checksum, and on conflict re-read and
reconcile before retrying. Do not use unguarded sequential replacement when the source may have changed. Keep conflict
tests on synthetic fixture entries.

## Phase Status

The helper indexed 12 tracked Markdown files, including six example entries and six public templates.
The templates logged YAML warnings for their unexpanded placeholders. All six entries were searchable over stdio, all
12 Markdown checksums matched after serving, and the database and logs were outside the mirror. The canonical vault
was unchanged.

Codex discovered `bm_search` and retrieved a known entry through its local app server. Claude Code reported a connected
server. Cursor CLI `mcp list-tools` listed 12 tools through the generated launcher. Hermes and Pi connected and each
listed 12 tools. These checks used isolated client configurations. Conflict outcomes are limited to the one isolated
MCP session described above.
