# Agent Access

This document records the verified Basic Memory indexing trial, safe fixture-only connection examples, vault visibility,
and observed write conflicts. Basic Memory 1.0.0 did not index a read-only fixture successfully. Do not point a
write-capable Basic Memory server at the canonical `library/` tree.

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

Until Basic Memory can index without changing canonical Markdown files, keep its process away from the live vault. Use a
disposable, writable copy for experiments. Keep Basic Memory's configuration, index, cache, and process home in separate
directories outside that copy. Compare the copy with its source before and after indexing; write tests intentionally
change their synthetic entries.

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
- [Basic Memory local install and MCP setup](https://docs.basicmemory.com/local/local-install)

The client formats above follow current client documentation. They establish a way to launch the server; they do not
show that a particular client successfully connects to this trial's project or that the server's tools are read-only.

## Visibility and Access

Basic Memory is intended to index the whole `library/` tree, including `private/`, internal entries, and `public/`. Any
Basic Memory client connected to a project that includes this tree may retrieve entries from all three visibility
levels. Repository access grants access to all vault content; grant repository access accordingly.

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

The read-only trial failed to index the six entries, so successful indexing remains unverified. Client configuration
formats were checked against their current documentation, but the five client connections were not tested end-to-end.
Conflict outcomes are limited to the one isolated MCP session described above.
