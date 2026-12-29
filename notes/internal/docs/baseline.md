---
id: fact-phase-4-baseline
type: fact
title: Phase 4 Baseline Audit
created: 2026-12-15
modified: 2026-12-15
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [documentation]
---

# Phase 4 Baseline Audit

Audit date: 2026-12-02. Tested commit: `889fcbd8bdce1e1d57915e9b6dfa6a79c0f1cea6`.
Phase 4 has **not passed**. The observations below are a partial baseline, not a known-good state.

## Environment And Commands

The audit cloned the local repository with `git clone --no-local` into an empty directory under `/tmp`. The host was
x86-64 Linux. Commands below ran in the clone using `env -i`, a new empty `HOME`, the host `USER` and `PATH`, and
`NIX_CONFIG='experimental-features = nix-command flakes'`. The host Nix store and inherited PATH were available, so
this is not a fresh machine or a complete proof of independence from the host. The shell tests create disposable local
services; an isolated user systemd manager was unavailable.

| Command | Result |
|---------|--------|
| `nix develop --command bash -c 'printf "nix develop entered successfully\\n"'` | Passed. |
| `nix develop --command bash -c 'source build/env.sh && .check'` | Failed, exit 101. Workspace Rust tests passed; Clippy then reported `match_same_arms` at `interfaces/cli/src/setup.rs:160`. Formatting and vault validation stages did not run. |
| `nix develop --command bash -c 'source build/env.sh && .test --all'` | Failed, exit 1. Environment, serve, validator, vault-commit, and watch shell suites passed; `tests/web-service.sh` failed to initialize the user systemd manager (`Failed to lookup RuntimeDirectory path`). Rust workspace tests passed. |
| `nix develop --command bash -c 'nix flake check'` | Failed, exit 1, in the treefmt formatting derivation. Its reported diff includes `tests/serve.sh`. |
| `nix develop --command cargo build --locked -p sot-cli` | Passed. |
| `nix develop --command bash -c 'source build/env.sh && sh tests/serve.sh'` | Passed. This suite uses fake NoteDiscovery and mirror components. |

The workspace tests included setup provider mocks, local Git setup, clone, broker reconnection, and web setup form
mapping. These are unit tests, not acceptance against real providers, browsers, or agent clients.

## Foundation Claims

These rows record the initial audit at `889fcbd`; later results are reconciled in the current follow-up at the end of
this document. A composite box is verified only if all of its claims were reproduced, not merely found in source or an
older report.

| Phase And Claim | Status | Evidence And Gap |
|-----------------|--------|------------------|
| 1: repository, license, vault skeleton, toolchain | Verified | Root README, LICENSE, flake, treefmt and `build/env.sh` exist; the fresh clone entered `nix develop`. |
| 1: six-type schema and required fields | Verified | `documentation/schema.md` and `build/validate-vault.sh` specify the six types, fields, visibility, lifecycle and naming; validator regression suite passed. |
| 1: examples and validator in check | Verified | Six example entries exist; `build/check.sh` invokes `build/validate-vault.sh`, and validator regression suite passed. The invocation in `.check` was not reached. |
| 1: visibility contract and directories | Verified | `documentation/schema.md`, `library/{public,internal,private}`, and the passing `tests/validate-vault.sh` cover placement; type folders are conventions. |
| 2: Basic Memory mirror, stdio, unchanged checksums | Unverifiable | `documentation/agent-access.md` records a historical trial; this audit did not reproduce the Basic Memory index, stdio session or checksums. |
| 2: Claude Code, Codex, Hermes, Pi and Cursor connections | Unverifiable | No actual client was connected during this isolated audit. Earlier documentation is historical evidence only. |
| 2: concurrent writes in one disposable MCP session | Unverifiable | No Basic Memory concurrent write test was run in this audit. |
| 2: Linux mirror state outside library | Unverifiable | `build/agent-mirror.sh` configures separate mirror and process state, but its full live workflow was not rerun. |
| 3: pinned NoteDiscovery and application integration | Verified | `flake.lock` pins `v0.36.0`; live headless app startup logged NoteDiscovery serving the clone’s `library/public/`. External-vault mounting failed as described below. |
| 3: shortcuts, shell suites, outside-Nix docs | Failed | Five shell suites passed, but `tests/web-service.sh` failed without a user systemd manager. `.web` and `.watch` exist and `documentation/notediscovery.md` documents outside-Nix use. |
| 3: Markdown round trip and stale hash 409 | Unverifiable | No live HTTP round trip or stale-hash request was run in this audit. |
| 3: browser create, edit, save, validate; authentication | Unverifiable | Authentication is documented; browser acceptance was not run. |
| 3: six templates and vault commit | Verified | Six template files exist under `library/public/_templates/`; `tests/vault-commit.sh` passed in the fresh-clone shell suite. |

## Vault Setup

The real CLI was built in the isolated clone and run through a pseudo-terminal with a temporary `HOME`, explicit
`SOT_VAULT_ROOT`, and a temporary config. With an existing empty TOML config, selecting local setup created a vault and
its initial commit, then panicked at `controller/engine/src/vault/setup/config.rs:91` (`index not found`) while saving
the configuration. An explicit nonexistent config was rejected before setup. This leaves a repository behind and does
not complete onboarding.

With a config initialized to `[vaults]`, the real CLI local path completed and saved its configuration. The Git log
showed `Initialize vault`, and the three visibility directories existed. A second CLI run cloned that local repository
and saved its own config; its `origin` pointed at the source. Broker reads and the full restart acceptance remain
unverified. The HTTP and existing-vault follow-up below does not establish browser interaction acceptance.

To test the external-vault validator assumption, a synthetic invalid Markdown file was placed under the disposable
local vault. From the fresh clone, `PRJ_ROOT=<clone> SOT_VAULT_ROOT=<local-vault> sh build/validate-vault.sh` returned
`vault: 6 entries valid` and exit 0: it checked the clone's `library/`, not the invalid external vault. This is a failed
external-vault validation acceptance criterion, not proof that the external note is valid.

The setup results can be reproduced from a fresh clone with a disposable directory `trial` outside the clone and an
empty `trial/home`. Build with `nix develop --command cargo build --locked -p sot-cli`. From the clone, run each command
in an interactive terminal; the CLI rejects non-terminal input. The audit used an otherwise empty environment with the
host `PATH`, `USER`, and Nix experimental features, as described above.

1. Create an empty `trial/empty.toml`. Set `SOT_VAULT_ROOT` to the absolute path `trial/local` and run
   `nix develop --command ./target/debug/sot-cli --config <trial>/empty.toml --setup`. Select local setup and accept
   the default path and name. The audit observed the panic, then confirmed the commit with
   `git -C <trial>/local log -1 --oneline`.
2. Create `trial/local2.toml` containing `[vaults]`. Repeat the command with the config path changed to
   `trial/local2.toml` and `SOT_VAULT_ROOT` set to `trial/local2`. Select local setup and accept both defaults.
   Inspect the saved config and the Git log.
3. Create `trial/clone-vault.toml` containing `[vaults]`. Run the same CLI with that config and `SOT_VAULT_ROOT` set
   to `trial/cloned-vault`. Choose clone, accept the destination and name, then enter the absolute path
   `trial/local2` as the source. Inspect `git -C <trial>/cloned-vault remote get-url origin`.
4. Write `invalid synthetic note` to `trial/local2/public/invalid.md`. From the clone, run
   `PRJ_ROOT=<clone> SOT_VAULT_ROOT=<trial>/local2 sh build/validate-vault.sh`. The audit observed exit 0 and six
   entries reported valid, although the external synthetic file has no frontmatter.

Replace `<trial>` and `<clone>` with absolute paths in these commands. The temporary paths, configs and vaults are
fixtures; do not use a personal vault for this reproduction.

### Live Web And Existing-Vault Follow-Up

A separate headless app run used a fresh temporary `HOME`, `PRJ_CACHE`, `SOT_STATE_DIR`, `SOT_VAULT_STATE_DIR`, and
`XDG_RUNTIME_DIR`, with `SOT_VAULT_ROOT` unset. An explicit TOML config selected a missing external vault. The app was
started with `nix develop --command ./target/debug/sot-cli --config <config> --open --headless`. The session file under
the temporary runtime directory supplied the private address and session token. Using the same authenticated HTTP
bootstrap as `tests/serve.sh` (`POST /_open/issue`, then a cookie jar), `GET /vault` displayed the setup form. A
`POST /vault/setup` with `name=web`, the external path, `source=local`, and the matching `Origin` returned HTTP 303;
`git -C <vault> log -1` showed `Initialize vault`, and the three visibility directories existed. The subsequent
`GET /vault` returned HTTP 200 while the index was preparing. This exercised real HTTP handlers, not an interactive
browser. The fresh-clone `tests/serve.sh` also passed its local web setup and configured-vault checks, using fake
NoteDiscovery and mirror components.

A further run with an explicit config selecting an existing external Git vault did not show the setup form. A synthetic
uncommitted note in that vault was returned by the web working-copy fallback using
`GET /vault?q=invalid+synthetic+note`. The vault index reported that Basic Memory could not be found in the isolated
home; therefore no indexed read or broker search/read was demonstrated. The launcher existed. Sending newline-delimited
JSON-RPC `tools/list` and a `tools/call` for `bm_write` through that launcher listed exactly `bm_search` and `bm_read`,
then rejected the write. `stat` on the live broker socket reported mode `600` and the audit user's UID. It was not
exercised from the four clients.

The Nix-provided NoteDiscovery did start in both real app runs, but its log identified the clone's `library/public` as
its notes directory, rather than the selected external vault's `public`. This does not meet the external-vault public
view criterion. The app was stopped after each run; persistence across restart of a working index and public view was
not tested.

GitHub and GitLab were not run: both create real remote repositories and require explicit owner approval. A future run
needs the provider account or namespace, an agreed throwaway repository name, a token authorized to create a private
repository there, and separate Git push authentication. Verify minimum provider permissions at the time of the run.
Setup does not push content. `controller/engine/src/vault/setup/mod.rs` reads `GITHUB_TOKEN`; `provider.rs` reads
`GITLAB_TOKEN` or `GITLAB_PRIVATE_TOKEN` and sends tokens in HTTP authentication headers. Provider errors record status,
and remote URLs are validated against embedded HTTPS credentials before being saved; this code inspection is not a
complete audit of all external HTTP, Git, or logging behavior. No real tokens were used or recorded.

## Broker And Clients

`controller/engine/src/vault/broker.rs` declares only `bm_search` and `bm_read`, rejects other tool calls, and sets the
socket mode to `0600`. The workspace tests passed broker tests including read-tool project pinning and stdio
reconnection after restart. A live launcher test also listed those two tools, rejected `bm_write`, and showed socket
mode `600` with the audit user as owner, as described above. This is not a complete security or client acceptance test.

Codex, Pi, Hermes, and VS Code were not connected to this isolated broker. Indexed search/read, a synthetic committed
note appearing after refresh, concurrent clients, startup while preparing the mirror, and unsafe socket path behavior
remain to be verified in the running system. `documentation/agent-access.md` contains client configuration and lifecycle
material, but its completeness against the current broker has not been accepted.

### Phase 2 Standalone Mirror And Same-Session Writes Follow-Up

On 2026-12-03, `build/agent-mirror.sh` ran with the installed Basic Memory 1.0.0 executable against a one-note synthetic
Git vault at commit `50d1b5508a0ddbe0a3e9c12d4f41c2fc737632f9`. The command was
`SOT_VAULT_ROOT=<fixture>/vault sh build/agent-mirror.sh <fixture>/mirrors /home/craole/.local/share/uv/tools/basic-memory/bin/basic-memory`.
Basic Memory indexed one note with zero failures and generated a stdio launcher in the isolated output directory.
Through that launcher, an MCP session negotiated protocol `2024-11-05`; `bm_search` for `cedar compass` returned
`public/memory/facts/phase-two-canary.md`, and `bm_read` returned its body. The original fixture and pristine source
copy both had SHA-256 `8b5143dd123b8a1d7b8c597361f80a787dfa5b50138a84581d4f8aaee6877d2b`. Basic Memory normalized its
separate mirror copy by adding a permalink; that prepared copy's SHA-256 was
`a715ac40571e9a3e03639d6f19db3cd6e48ae9471e152da1dcdea584d1b42d23` before and after the read-only stdio search/read. All
homes, databases, caches, and fixtures were under `/var/tmp`; no personal Basic Memory store or client config was used.
This reproduces the standalone helper's mirror, stdio, and source-preservation path with synthetic content.

### Public-Only Standalone Mirror Acceptance

On 2026-12-03, the public-only mode was run against a disposable external Git vault containing one committed public
entry and synthetic internal and private canary entries. The invocation, with disposable paths anonymised, was:

```sh
nix develop -c env \
  SOT_VAULT_ROOT=<fixture>/library \
  sh build/agent-mirror.sh --public-only \
  <state> /home/craole/.local/share/uv/tools/basic-memory/bin/basic-memory
```

The executable reported Basic Memory 1.0.0; the generated MCP server reported `serverInfo.version` 4.1.3 and
negotiated protocol `2025-03-26`. The helper indexed one note with zero failures.

Through the generated launcher, `bm_search` found the public canary. Searching for the private canary returned no
private path or content (the only result was the public fixture note). `bm_read` returned the public path and content;
reading the private path returned `NOT_FOUND`, echoing only the requested path. The pristine source and indexed mirror
each contained exactly the committed `public/public-canary.md`. Scanning every file in the generated run state found no
synthetic internal or private canary marker. The fixture's Git status and file hashes were unchanged, and the serving
process exited successfully.

The disposable fixture, output state, generated launcher, and model cache were removed after the run. This is evidence
for one synthetic standalone snapshot using real Bubblewrap and Basic Memory. It does not establish an identity
boundary, app-managed broker behaviour, two-agent review, general secret or private-reference detection, or acceptance
in Codex, Pi, Hermes, and VS Code.

### Prepared Public Mirror Shape Check

The public-only mirror helper now rechecks its pristine source against the pinned Git blobs after writable preparation
and compares source and prepared mirror paths and entry types before building the serving index. Synthetic regression
tests accept changed mirror bytes and reject renamed or extra paths, type changes, symlinks, and hard links; a helper
fixture confirms an added file stops the run before serving index preparation. These checks do not establish that
prepared Markdown contents match the source or that normalization is limited to permalink changes. They are
point-in-time checks and do not protect against later same-user mutation.

On 2026-12-04, the updated `build/agent-mirror.sh --public-only` ran in `nix develop` with Basic Memory 1.0.0 against
one committed synthetic public fact in a temporary external Git vault. It used an empty temporary home and fresh cache
with a cleared inherited environment; Basic Memory downloaded its public embedding model without credentials. The
writable preparation indexed one note with zero failures, the new path/type check passed, and the separate serving
index also indexed one note with zero failures. The temporary vault, caches, and state were removed. This confirms
compatibility for that fixture only. The helper's read-only host-root bind and repository masks do not establish
host-secret or agent identity isolation.

The prepared-mirror check also compares non-Markdown bytes directly, with per-file and total byte limits. Synthetic
tests reject a same-size changed asset and an oversized prepared asset while allowing changed Markdown bytes. A separate
real Basic Memory 1.0.0 public-only run with a fresh cache and five synthetic files passed the check for two unchanged
non-Markdown assets; the other three files used Markdown extensions. The run used temporary state and no credentials,
and the state was removed. This is compatibility evidence for that fixture, not verification of Markdown content or
an identity boundary.

Prepared Markdown is also read within the verifier's per-file and shared total byte limits, with changes during each
read rejected. Synthetic tests cover both Markdown suffixes, oversize and aggregate limits, and a file changed during
reading. This bounds the read only; it does not compare Markdown with the source or establish immutability afterward.
In a further Basic Memory 1.0.0 trial using one synthetic public note, an empty temporary home, and a fresh model cache,
preparation and serving each indexed one note with zero failures, and the bounded Markdown read passed. The helper
finished successfully, but the wrapper exited nonzero when its cleanup encountered frozen directories; owner write
permission was restored and the isolated fixture was then removed. No credentials were passed. This is compatibility
evidence for one fixture, not content equivalence or isolation.

### Basic Memory Normalization Samples

On 2026-12-04, a separate run of the public-only helper used Basic Memory 1.0.0 against five synthetic Markdown files
in a temporary external Git vault. The run used a cleared environment, empty temporary home, and fresh cache; no
credentials were passed. The path/type check passed. The fixture and its state were removed.

For the three files without a permalink but with frontmatter, Basic Memory added a generated permalink and removed the
final body newline. A CRLF file was rewritten with LF line endings, and inline nested YAML was formatted as block YAML.
A file with an existing custom permalink remained byte-for-byte unchanged. A file without frontmatter gained a
permalink, a filename-derived title, and `type: note`, and its final body newline was removed. These observations
cover only this fixture and Basic Memory version; they do not define all permitted normalization or verify semantic
equivalence. The helper's host-root bind does not establish host-secret isolation.

### Basic Memory Runtime Namespace Probe

On 2026-12-04, a disposable probe on this NixOS host launched installed Basic Memory 1.0.0 with a filesystem view
assembled by Bubblewrap instead of binding the host root. Its UV-installed Python interpreter and tool environment
were mounted read-only at their existing paths, as were `/nix/store`, `/lib64`, and the host's nix-ld library
directory. A temporary synthetic project and all writable state were mounted at `/state`; the environment was cleared
and populated only with local configuration, cache, and loader variables. `--unshare-net` requested a separate network
namespace; this probe did not test all possible network access or establish absolute network isolation.

The following captures the tested commands. Set `UV_ROOT` to the installed UV data directory, and use a host with the
same NixOS nix-ld layout, Bubblewrap, GNU `timeout`, Python 3, and Basic Memory 1.0.0. The UV interpreter symlinks must
resolve inside the mounted `python` directory. The Nix store and library directory reflect that particular host, so
these commands are not a portable runtime closure or a guaranteed setup for another installation.

```bash
probe_dir=$(mktemp -d)
trap 'rm -rf "$probe_dir"' EXIT
mkdir -p "$probe_dir"/{home,config,cache,vault}
printf '# Synthetic Canary\n\nDisposable public probe.\n' > "$probe_dir/vault/canary.md"
args=(--ro-bind /nix/store /nix/store --ro-bind /lib64 /lib64
  --ro-bind /run/current-system/sw/share/nix-ld/lib /runtime-libs
  --ro-bind "$UV_ROOT/tools/basic-memory" "$UV_ROOT/tools/basic-memory"
  --ro-bind "$UV_ROOT/python" "$UV_ROOT/python"
  --bind "$probe_dir" /state --proc /proc --dev /dev --tmpfs /tmp
  --unshare-net --die-with-parent --clearenv
  --setenv HOME /state/home --setenv BASIC_MEMORY_CONFIG_DIR /state/config
  --setenv XDG_CACHE_HOME /state/cache --setenv BASIC_MEMORY_FORCE_LOCAL true
  --setenv BASIC_MEMORY_CLOUD_MODE 0 --setenv BASIC_MEMORY_AUTO_UPDATE false
  --setenv NIX_LD /runtime-libs/ld.so --setenv NIX_LD_LIBRARY_PATH /runtime-libs
  --chdir /state)
bm="$UV_ROOT/tools/basic-memory/bin/basic-memory"
bwrap "${args[@]}" -- "$bm" project add synthetic /state/vault --default --no-wait
printf '%s\n' \
  '{"jsonrpc":"2.0","id":1,"method":"initialize","params":{"protocolVersion":"2024-11-05","capabilities":{},"clientInfo":{"name":"probe","version":"1"}}}' \
  '{"jsonrpc":"2.0","method":"notifications/initialized"}' \
  '{"jsonrpc":"2.0","id":2,"method":"tools/list","params":{}}' |
  timeout 30s bwrap "${args[@]}" -- "$bm" mcp --project synthetic > "$probe_dir/result"
python3 -c 'import json,sys; r=[json.loads(x) for x in open(sys.argv[1]) if x.startswith("{")]; print([(x.get("id"), bool(x.get("result")), bool(x.get("error"))) for x in r]); print(len(next(x["result"]["tools"] for x in r if x.get("id")==2)))' "$probe_dir/result"
```

Run these commands inside `nix develop`. Project creation succeeded without indexing; initialization and tool listing
returned success with 12 tools. An earlier narrower library-path attempt failed first on `libstdc++.so.6`, then on
`libz.so.1`; the host nix-ld library directory supplied the dependencies needed for this limited probe. The temporary
state was removed. That initial probe did not exercise indexing, search, or serving from a read-only mirror.

A separate follow-up used the same host runtime mounts, cleared environment, and network namespace with a synthetic
note, an empty offline model cache, and separate preparation and serving state. Preparation mounted the mirror writable;
a fresh serving database indexed it with the mirror mounted read-only. Each full-text phase reported one note indexed
and zero failures, and the mirror's SHA-256 was unchanged during serving preparation. Both project-add commands exited
nonzero because the unavailable embedding model caused vector indexing to fail. The Basic Memory MCP server then
initialized, returned the synthetic note in a text-mode `bm_search`, and returned its body and preparation-added
permalink through `bm_read`. Both responses reported `isError: false`. Temporary state was removed. This follow-up
shows only those operations on this host, not complete indexing or a portable runtime closure.

A further disposable run started with a fresh temporary model cache. With networking available only to preparation,
Basic Memory downloaded the public FastEmbed model and indexed and embedded one synthetic note with zero errors. A
separate serving database then indexed and embedded the same note with the mirror mounted read-only, the downloaded
cache, `--unshare-net`, and `HF_HUB_OFFLINE=1`; both project-add commands exited successfully. The mirror's SHA-256
was unchanged during serving preparation. This run did not exercise MCP retrieval. Its temporary state and downloaded
model were removed; it establishes complete indexing for this one synthetic note on this host, not a portable closure
or absolute network isolation.

None of these probes used private-vault content or exercised adversarial namespace canaries. The UV Python tree, tool
directory, and Nix store remain broadly readable inside this view. This is not standalone broker acceptance or evidence
of same-user identity or host-secret isolation. Before integrating a constructor, establish its runtime closure and
provenance and test the actual serving command, public mirror, separate writable state, mount aliases, and namespace
canaries on supported hosts.

### Descriptor-Backed Mount Probe

On 2026-12-04, Bubblewrap 0.13.1 on this host accepted `--ro-bind-fd` for an inherited descriptor to a synthetic
directory. The probe opened the directory, renamed it, created a replacement at the old path, and passed the open
descriptor to Bubblewrap. The mounted marker came from the original directory, and the final sandboxed shell did not
have that descriptor open. A nonexistent descriptor and an uninherited high-numbered descriptor failed. A separate
private user and mount namespace successfully created a bind alias of a synthetic directory; the alias disappeared
when the namespace exited. Temporary fixtures were removed.

One uninherited low-numbered descriptor did not fail at the mount step: Bubblewrap appeared to reuse descriptor 3
internally. A future launcher must explicitly manage descriptor inheritance and identity, not assume a closed number
will remain invalid. These point-in-time probes do not establish alias detection, race resistance, a portable runtime
closure, host-secret isolation, or a public broker boundary. The implementation owner must design and test those
properties before integration.

The reproducible synthetic probe `nix develop --command python3 tests/bubblewrap-fd-probe.py` passed on this host. It
repeated the rename, descriptor closure, uninherited high-descriptor rejection, and private bind-alias checks. It
reports a skip when its Linux/Nix runtime or namespace prerequisites are unavailable; the alias check can skip
separately. It is an explicit probe and is not part of the shell suite.

### Direct Pi Skill Sidecar Trial

On 2026-12-04, Pi 1.6.0 used local Ollama `qwen3:4b-instruct` with an explicitly supplied synthetic skill and
sidecar in a temporary fixture. Its startup listed the skill and advertised only the read tool. The first model turn
guessed a nonexistent sidecar path without reading the skill; the tool returned an error, and the final answer reported
the missing file. In a second run, the prompt explicitly directed Pi to read the skill file first. Pi read that file,
then read the referenced sidecar successfully; its final answer reproduced the synthetic marker. Both runs exited zero.

The trials used Pi's unwrapped Nix-store executable, a cleared environment, temporary home and client configuration,
no credentials, and a Bubblewrap view with the Nix store and synthetic fixture but no host-root bind. MCP, extensions,
context files, prompt templates, and themes were disabled. The host network was shared to reach Ollama, so egress was
not restricted. Temporary state was removed. The skill was supplied directly, not retrieved from the SOT broker or
materializer. This establishes the observed directed Pi read, not two-client acceptance or an identity boundary.

### Direct Hermes Skill Sidecar Attempt

On 2026-12-04, a directed Hermes 0.23.0 trial used a synthetic skill and sidecar in a temporary `HERMES_HOME`,
with the `skills` toolset selected and bundled-skill seeding disabled. The prompt asked Hermes to read the skill and
its sidecar with `skill_view`. An initial launch rejected `--run-budget` before a model request. A second launch used
local Ollama `qwen3:4b-instruct` and an external 90-second timeout; it emitted an initialization event, then timed out
with exit 124. No tool call or final answer was observed, so sidecar retrieval was not established.

The trial used a cleared environment, temporary home and configuration, no credentials or private vault, and a
Bubblewrap view with the Nix store and synthetic fixture but no host-root bind. The host network was shared to reach
Ollama, so egress was not restricted. Temporary state was removed. The skill was provided locally, not by the SOT
broker or materializer; this does not establish two-client acceptance or an identity boundary.

### Direct Codex Skill Sidecar Attempt

On 2026-12-04, Codex CLI 0.170.0 ran against local Ollama `qwen3:4b-instruct` with a synthetic skill and sidecar in
an isolated `CODEX_HOME`. Its first launch failed to discover Ollama without a localhost hosts entry. With a synthetic
localhost mapping, a second launch emitted a thread-start event, a fallback model-metadata warning, and a turn-start
event, then hit the external 90-second timeout with exit 124. No tool call or final answer was observed.

The trial used a cleared environment, temporary home and client configuration, no credentials or private vault, and a
Bubblewrap view with the Nix store and synthetic fixture but no host-root bind. Codex's read-only execution sandbox
was requested. The host network was shared to reach Ollama, so egress was not restricted. Temporary state was removed.
The skill was local to the client, not supplied by the SOT broker or materializer; this does not establish a sidecar
read, two-client acceptance, or an identity boundary.

### Materialized Skill Client Follow-Up

At the materializer implementation commit, isolated Pi and Hermes trials each used `sot-cli --materialize-skill` with a
synthetic stdio MCP fixture and a temporary client home. Both materializations succeeded and each client discovered its
synthetic local skill. Pi's startup prompt listed `sample-bundle`; on a second, explicitly directed attempt, its `read`
tool returned the expected synthetic sidecar marker without an error. That model run timed out after 60 seconds without
final assistant text. The first Pi attempt guessed a wrong sidecar path. Hermes listed its synthetic skill, but a
75-second local model attempt timed out without a tool call; sidecar retrieval was not established for Hermes.

The trials used synthetic protocol responses rather than the live SOT broker, local Ollama models, and isolated client
homes. Temporary client, fixture, and build state were removed. This establishes the observed materialization and Pi
tool read, not two-agent sidecar retrieval, private identity isolation, or Codex or VS Code acceptance.

A follow-up Codex trial materialized a synthetic skill into an isolated `CODEX_HOME/skills` directory. A local Ollama
model attempt timed out after 60 seconds without discovery or retrieval evidence. A namespaced model-name attempt
failed during model lookup. Temporary state was removed. A separate Hermes diagnostic found that its small local model
was rejected for insufficient context, while bounded requests to the larger local model timed out even for a trivial
prompt. These observations do not establish a skill delivery defect or client acceptance.

### Cross-Agent Public Skill Retrieval Attempt

On 2026-12-03, a disposable Git fixture with one public skill bundle, a Markdown sidecar, and synthetic internal and
private canaries was passed through `build/agent-mirror.sh --public-only` with real Bubblewrap and the installed
Basic Memory 1.0.0 executable. The helper indexed two public Markdown files with zero failures. The public bundle was
copied from that snapshot into separate temporary client homes; no selected vault or personal client configuration was
used. Basic Memory preparation downloaded its public embedding model from Hugging Face; no external agent-provider
request was made.

Hermes 0.23.0, with a temporary `HERMES_HOME`, listed `public-only-probe` as one enabled local skill. This confirms
local skill discovery only; no Hermes model turn or sidecar read was run. Pi 1.6.0 was launched with a temporary
`PI_CODING_AGENT_DIR`, an explicit `--skill` path to the public bundle, only its read tool enabled, and local Ollama
`qwen3:0.6b`; it exited successfully with empty output and no verification phrase. Codex CLI 0.170.0 was run with
isolated `HOME` and `CODEX_HOME`, local Ollama `qwen3:4b-instruct`, and a read-only sandbox. It produced no output for
about two minutes and was interrupted. That Codex attempt also did not place the bundle under `CODEX_HOME/skills` or
pass an explicit skill path, so it does not test Codex skill discovery.

No client produced a model-backed sidecar retrieval result. All fixtures, snapshots, caches, and temporary client homes
were removed. Cross-agent skill discovery and relative sidecar reads remain unverified; this attempt is not acceptance
for Codex, Pi, or Hermes delivery.

A separate writable synthetic project tested concurrent writes in one Basic Memory stdio MCP session. The installed
executable reported `Basic Memory version: 1.0.0`; the MCP initialize response negotiated protocol `2024-11-05`.
Eight `tools/call` requests for `bm_write` were sent with distinct identifiers and unrelated topics before responses
were read. All eight responses had `isError=false` and reported `Created` with the requested path and a checksum.
Immediately afterward, only six Markdown files existed under the project: `topic-02.md` and `topic-04.md` through
`topic-08.md`. The returned identifiers `concurrent/topic-01.md` and `concurrent/topic-03.md` were checked with
`bm_read` in a new session; Basic Memory returned both bodies while those files were still absent on disk. Five seconds
after the original write responses, all eight files existed at their returned paths and their titles and bodies matched
the requests. An earlier batch of near-identical notes also showed an immediate mismatch but produced Basic Memory
similar-note warnings, so it is not independent evidence of a concurrency defect. The unrelated-topic batch is the
clean result.

This does not establish permanent write loss or a specific upstream defect. It does show that a successful `bm_write`
response and an immediate `bm_read` result did not guarantee that every Markdown file was already visible on disk in
this run. The concurrent-write test is complete, but it does not establish immediate file visibility or crash
durability. For workflows that consume the filesystem, wait for each requested path and verify its content before
validation or commit; fail the workflow if it does not materialize within the chosen timeout. The
disposable fixture and all Basic Memory state were kept outside the checkout and removed after the test.

## Literal Library Assumptions

The inventory command was `rg -l library build tests -g '*.sh'` and `rg -l library --glob '*.rs'`. Inspect each use
before changing it: a default or fixture is not necessarily an external-vault bug.

- Scripts: `build/agent-mirror.sh`, `build/dump.sh`, `build/notediscovery.sh`, `build/validate-vault.sh`, and
  `build/vault-commit.sh`. The mirror also uses `library` as an internal mirror name; the validator and commit script
  contain literal repository paths.
- Tests: `tests/serve.sh`, `tests/validate-vault.sh`, and `tests/vault-commit.sh` create or inspect `library/` fixtures.
- Rust: `controller/engine/src/vault/working.rs` includes a `library` fallback. The search also finds
  `configuration/src/toolchain.rs`, where `library` is part of the Rust toolchain source path, not a vault assumption.

## Remaining Acceptance Work At Initial Audit (2026-12-02)

This section records the open items and checkout state observed in the initial audit of commit
`889fcbd8bdce1e1d57915e9b6dfa6a79c0f1cea6`. It predates the dated follow-ups later in this file. Read those follow-ups
as additional evidence; they may supersede an earlier observation, but do not by themselves close a composite roadmap
gate. The statement below that no `.github` workflow was present describes that initial checkout only.

The owner and coordinator need to resolve or explicitly schedule the observed setup panic, Clippy error, formatting
failure, external-vault validation and NoteDiscovery mount gaps, missing isolated Basic Memory, and systemd test
prerequisite. Rerun all Phase 4 checks from a fresh clone, including a fresh VM or container. Complete both CLI and web
acceptance for local, clone and existing-vault paths, then obtain explicit authorization and credentials for each hosted
provider. Complete the live broker and four-client matrix, Phase 3 collaborator and development-browser items, and the
client lifecycle documentation review. At that audit point, no `.github` workflow directory was present in the tested
checkout, and the fresh-clone CI gate remained open. Update the roadmap's Known-Good State only after the phase gates
pass.

## Follow-Up At 339c6a3

On 2026-12-02, a fresh `git clone --no-local` of commit `339c6a30f4a53130d1baf74e01d534d2f2eefcf2` was tested on
x86-64 Linux in a new `/tmp` directory. Each command ran inside an `env -i` environment with a new empty `HOME`, the
host `USER` and `PATH`, and `NIX_CONFIG='experimental-features = nix-command flakes'`. The shared host Nix store and
PATH remained available; this is not the required fresh VM or container. The earlier results above describe the older
commit and remain historical, rather than current claims.

| Command | Result |
|---------|--------|
| `nix develop --command bash -c 'printf "development shell started\\n"'` | Passed. |
| `nix develop --command bash -c 'source build/env.sh && .check'` | Passed: workspace tests, Clippy, formatting and validation completed; six entries valid. |
| `nix develop --command bash -c 'source build/env.sh && .test --all'` | Failed, exit 1. Five shell suites and Rust workspace tests passed. `tests/web-service.sh` failed to initialize the user systemd manager: `Failed to lookup RuntimeDirectory path` and `Failed to initialize manager`. |
| `nix develop --command bash -c 'nix flake check'` | Passed for the host system; Nix reported that incompatible `aarch64-darwin` and `aarch64-linux` checks were omitted. |
| `nix develop --command cargo build --locked -p sot-cli` | Passed. |

The local CLI setup was repeated through a pseudo-terminal with an empty existing TOML config and an isolated
`SOT_VAULT_ROOT`: `nix develop --command ./target/debug/sot-cli --config <empty-config> --setup`. Choosing local setup
and accepting the suggested path and name completed and saved configuration without the previous panic.

A disposable external Git vault was created with a committed synthetic note at `public/canary.md`. Setting
`PRJ_ROOT=<clone> SOT_VAULT_ROOT=<external-vault>` and running
`nix develop --command sh build/validate-vault.sh` rejected both that intentionally nonconforming note and a second
invalid synthetic note as missing frontmatter, exit 1. This verifies the validator inspected the external vault for this
case. An initial attempt outside the Nix shell failed to link with the host Rust toolchain and did not test validation.

For the live test, the app was started with an explicit configuration selecting the external vault, isolated home,
cache, state and runtime directories, and `SOT_VAULT_ROOT` unset:
`nix develop --command ./target/debug/sot-cli --config <config> --open --headless`. The host's installed Basic Memory
1.0.0 executable was supplied as `SOT_BASIC_MEMORY`; its configuration and caches were generated in disposable state,
not the personal Basic Memory store. No personal client configuration was modified. The first run still reported index
preparation at 30 seconds; on a later run using the same disposable state, the page reached its ready state.

Real NoteDiscovery logged `<external-vault>/public` as its notes directory, logged one indexed note, and returned HTTP
200 at its local root. This corrects the earlier observed wrong-directory behavior for this selected-vault case; no
interactive browser edit or restart acceptance was performed. Through the generated broker launcher, JSON-RPC
`tools/call` for `bm_search` with query `marmalade nebula` returned the committed synthetic note, and `bm_read` with
identifier `public/canary.md` returned its content. These are live broker requests, not Codex, Pi, Hermes or VS Code
client acceptance. Refresh after a new commit, concurrent clients, unsafe socket paths, and all four client checks
remain open. Hosted provider setup still requires specific authorization.

### Broker Refresh And Safety Follow-Up

Using the same disposable external vault and isolated Basic Memory state at commit `339c6a3`, the headless app was
started with `nix develop --command ./target/debug/sot-cli --config <config> --open --headless`. The initial broker
`bm_read` returned the committed `public/canary.md`. Eight separate generated-launcher processes issued `bm_read` for
that note concurrently; all eight returned its synthetic content. This exercises concurrent launcher requests, not the
four named client applications or a concurrent refresh.

A second synthetic note, `public/refresh.md`, was committed to the disposable vault with `git add` and `git commit`.
After authenticating to the private app as in the previous web follow-up, `curl -X POST <private-url>/vault` with the
session cookie and matching `Origin` returned HTTP 303. Polling `bm_read` through the existing launcher returned the new
note after the refresh. The app was stopped and started again with the same vault state and a fresh runtime directory;
the launcher file's SHA-256 was unchanged, and both the original and refreshed note were readable after restart. This
was a sequential restart; a request held open across the restart was not tested.

Broker socket handling was tested with three separate disposable state directories. The socket path was derived as
`/tmp/sot-mcp-<uid>-<first-24-hex-digits-of-sha256(state-directory)>/broker.sock`, and the parent directory was
created with mode `700` before each app launch:

- A regular file at `broker.sock` caused the app log to report `refusing to replace a non-socket MCP broker path`;
  the file and its synthetic contents were preserved.
- A symlink at `broker.sock` produced the same refusal; the symlink and target contents were preserved.
- A Unix socket bound and closed by a disposable Python process was left at the path. App startup created the broker
  launcher over this stale socket; this test did not issue a tool request through that particular broker instance.

These checks do not cover an unsafe parent directory owned by another user, every possible stale-path race, refresh
while clients are actively querying, or the named client acceptance matrix.

### Isolated Client And Container Availability

With the disposable broker running against the same synthetic vault, Pi and Hermes were configured using separate
fixture-only homes, then tested without touching their normal user configurations:

- `PI_CODING_AGENT_DIR=<trial>/pi pi mcp list --json`, using the packaged Pi 1.6.0 executable directly, reported the
  fixture server connected with exactly `bm_search` and `bm_read`. The normal `pi` wrapper names personal environment
  files, so it was not used for this isolated run.
- `HERMES_HOME=<trial>/hermes hermes mcp test sot-fixture` returned exit 0, connected to the fixture launcher, and
  discovered the same two tools.
- `CODEX_HOME=<trial>/codex codex mcp list` returned exit 0 and listed the configured fixture server as enabled. This
  command did not establish a live connection or call a tool. Codex also warned that it would not create helper binaries
  inside a temporary directory.

The commands ran with a separate `HOME` and otherwise cleared environment apart from the required executable path and
client configuration variables. They verify Pi and Hermes discovery, not model-backed calls, search/read in those
clients, or refresh in those clients. VS Code was available but was not exercised. Codex, Pi, Hermes and VS Code
search/read acceptance remains open; direct broker requests do not substitute for it.

`podman info --format '{{.Host.Security.Rootless}}'` failed with `newuidmap` reporting `Operation not permitted`;
repeating it with a disposable home and runtime directory and the `vfs` storage driver returned exit 125 with the same
failure. `unshare --user --map-root-user sh -c 'id -u'` succeeded and printed `0`, but this alone is not a clean machine
or a full container test. No `qemu-system-x86_64`, `virsh`, or `virt-install` executable was found on PATH. No fresh VM
or container installation was performed.

### Codex And Pi Search And Read

On 2026-12-02, isolated client configurations connected to a broker serving a disposable synthetic vault. Actual
Codex CLI tool calls searched for `marmalade nebula` and read `public/canary.md`; both returned the synthetic note.
After a separate vault commit and broker refresh, a new isolated Codex process searched for `amber otters` and read
`public/unique-refresh.md` successfully. This did not test one Codex session remaining open across the refresh.

Pi 1.6.0, using a local Ollama `qwen3:4b-instruct` model and isolated configuration, called `bm_search` and `bm_read`
for the original synthetic note. Both calls succeeded and returned its content. A separate isolated Pi process also
searched for and read a newly committed synthetic note after a broker refresh. This did not test a Pi session held open
across refresh. These runs did not change the normal client configurations or use personal vault entries.

On 2026-12-02, the owner tested VS Code Copilot against the `source-of-truth` MCP server. The supplied screenshot
shows `bm_search` returning a matching vault entry and `bm_read` returning that entry. A later screenshot shows both
calls returning a newly committed synthetic note after SOT was restarted and its new index became ready. Before the
restart the broker returned no match; the reason its older snapshot had not been refreshed was not established. This
does not establish refresh in a running app without restarting it.

An isolated harness using Hermes 0.23.0's MCP client implementation connected to the broker and called `bm_search`
and `bm_read` successfully on a synthetic note. A separate model-driven Hermes chat produced no response or tool calls
during the observation period and was stopped. A later isolated retry reached the local Ollama endpoint but again
produced no response or tool calls before timeout; the cause was not established. Agent-driven calls and refresh
through Hermes remain unverified.

### Persistent Client And Queued Refresh Follow-Up

The fix committed as `612a6f8` was tested before commit using the same code and disposable synthetic vaults. A
persistent generated launcher read an initial note, then read a newly committed note after `POST /vault` refreshed the
running app; the new snapshot matched the committed vault revision. This was a broker launcher, not a named client.

In a separate integration run with real Basic Memory, a wrapper held the first completed index preparation while a
second synthetic note was committed. A refresh requested during that preparation was queued. After the wrapper was
released, the second snapshot matched the new vault revision and the broker read the new note. The automated state
regression and full `.check` passed. These tests do not establish the cause of the earlier owner's stale VS Code
snapshot or demonstrate an in-place refresh through VS Code.

### GitHub Provider Acceptance

With explicit authorization, the real CLI created the private throwaway repository
[`craole-cc/sot-phase4-audit-1796245975-1835482`](https://github.com/craole-cc/sot-phase4-audit-1796245975-1835482)
using a token passed only in the process environment. An isolated empty config was used. GitHub reported the repository
as private and without a default branch before the separate push. The local `Initialize vault` commit was
`7e6ef4846afb1d2b17939ad7186e6357302afafa`. A separate `git push -u origin HEAD`, using a temporary command-line
`gh auth git-credential` helper, succeeded; the remote branch SHA matched the local initial commit. The saved HTTPS
remote contained no credential. The configured-vault validator passed with zero entries.

A compliant synthetic public note was then committed locally without pushing it. With an isolated home and state,
`nix develop -c ... sot-cli --config <config> --open --headless` started real NoteDiscovery, which logged that it served
the external vault's `public/`, indexed one note, and returned HTTP 200. The live broker `bm_read` returned that
synthetic note. After stopping and restarting the app with the same state, NoteDiscovery again logged the external
public directory and one note, and the broker again returned the note. The synthetic commit was not pushed.

A separate authenticated headless web setup submitted `source=github`, owner and repository to `POST /vault/setup`,
which returned HTTP 303. It created another private throwaway repository,
[`craole-cc/sot-phase4-audit-web-1796245975-1835482`](https://github.com/craole-cc/sot-phase4-audit-web-1796245975-1835482),
and a local initial commit. GitHub showed no default branch before a separate authenticated Git push, which succeeded.
NoteDiscovery logged this second vault's `public/` directory. The web test exercised HTTP handlers, not an interactive
browser or a full repeat of all broker and restart checks. Both hosted repositories and isolated local directories
remain for owner review and cleanup; no provider credentials were written to vault config or remote URLs.

### Hosted CI And GitLab Status

The hosted fresh-clone CI [run 46970779433](https://github.com/craole-cc/source-of-truth/actions/runs/46970779433)
passed on commit `1a3aec1`. This result applies to that commit; it does not establish the result for later commits.

The owner explicitly deferred the real GitLab provider test. GitLab repository creation, separate push, and full
end-to-end acceptance remain unverified.

## Rules Delivery And Agent Acceptance

An isolated clone at `c7a6f1b` ran a real broker against the sample vault. `bm_search` found the Rust error rule, and
`bm_read` returned the Rust core, error-module, and macro entries. A separate Codex agent fetched the core and ten
applicable entries through the broker before creating a disposable Rust crate. Basic Memory normalized the returned
YAML frontmatter; this test does not show that the broker delivers source bytes unchanged.

The zero-correction acceptance test **failed**. Independent `cargo check --offline` in the project's Nix environment
reported Rust error `E0432`: the generated `src/error.rs` referred to `self::core` from inside `prelude`, where `core`
is a sibling rather than a child module. The generated error module also exposed additional public items beyond the
specified `Error`, `Result`, and `Report`, and the crate contained no tests. No generated code was corrected during
review.

The agent ran `cargo fmt`, which changed its initial two-space indentation to the default four spaces. The disposable
crate did not contain the repository's `.rustfmt.toml`, even though the agent had read the formatting rule. This is a
fixture or delivery gap and does not show that the agent ignored a provided formatter configuration. The agent's own
build attempts also encountered DNS and linker-environment failures; the later Nix check established the separate
source compilation error above.

### Second Independent Agent Attempt

A second independent test used a fresh clone at `39cd3fb` and supplied the intended formatter configuration. The
agent searched for rules through the broker and read the returned paths. Direct `bm_read` requests using rule IDs
failed; search followed by path-based reads worked. The agent produced a disposable crate with no human edits; its
`cargo build --offline`, `cargo test --offline` (three tests), and `cargo fmt --check` passed after it ran `cargo fmt`.

The zero-correction acceptance gate remains open. An independent Clippy check failed on `double_must_use`. Review also
found the required `error/core.rs` structure absent and `Report` missing from the internal prelude. The independent
check ran `nix develop <clone> --command cargo clippy --offline --all-targets -- -D warnings` from the generated crate.
These observations are separate from the first attempt's failed compilation and missing formatter fixture.

### Third Independent Agent Attempt

An independent trial at `2df9672` produced a disposable crate without human edits. The agent made its own corrections,
and independent build, test, formatting, and Clippy checks passed. The crate still deviated from the error-module rule:
`error.rs` exposed `PercentageError` and `PercentageResult` aliases and a public `prelude`, in addition to the three
specified exports. The zero-correction acceptance gate therefore remains open despite the passing mechanical checks.

The coordinator should address ID-based retrieval and the remaining rule delivery and enforcement gaps, then repeat
the independent crate test and count corrections. Verify stable broker output and measure the token budget separately;
successful rule retrieval alone does not satisfy either gate.

### Fourth Attempt Interrupted Before Generation

An isolated fourth attempt used a clean clone at `9f9eed4`. Its agent event log recorded an account usage-limit error
immediately after the turn started. The agent produced no Rust source, and no build, behavior, formatting, Clippy, or
public API checks ran. The attempt does not count as an acceptance result. No trial process remained during the
follow-up inspection; the isolated copy of the agent credential was removed, and the fixture and event log were kept.
The coordinator must repeat the trial after agent access is available and review the generated output without editing
it.

### Fresh Independent Worker Trial

A separate worker used a clean clone at `9f9eed4`, an isolated app-managed SOT broker, and a disposable Rust port
parser. It read the core first, searched for its rule IDs, and read the ten applicable scoped rules through the broker.
The worker produced the crate without human edits and ran the formatter itself. An independent rerun in the clone's Nix
environment passed build, four behavior and API tests, formatting with a byte-identical copy of `.rustfmt.toml`, Clippy
with warnings denied, and the rustdoc error-export checker. The checker found exactly `Error`, `Report`, and `Result` in
the error module.

The zero-correction gate remains open. The `ports` public prelude exports `parse_port` without the owning module's
contextual name, and the crate root directly re-exports that function without forwarding its public prelude. A later
review corrected the earlier import finding: `error/core.rs` uses its module's private prelude to avoid importing its
own definitions, consistent with the imports rule's dependency-cycle exception. The root error type exports are
explicitly required by the error-module rule. No generated source was changed during review. The retained trial at
`/tmp/sot-fresh-trial.nnBGre/` contains the crate, broker exchanges, report, and check logs; it is temporary evidence,
not a durable repository file.

### Exact Rule Source Follow-Up

An isolated app and broker used Basic Memory 1.0.0 and a sample-vault snapshot at `9f9eed4`. Search found the Rust
core and a normal `bm_read` succeeded. An initial exact-source attempt failed: Basic Memory had added frontmatter to its
preparation copy. After retaining a separate pristine archive, `bm_read` with `exact_source: true` returned 854 bytes
identical to `git show 9f9eed4:library/public/rules/rust/core.md`. Its reported snapshot commit and SHA-256 matched
independent calculations. This is one live rule read, not a token-budget measurement or proof of cache behavior.

### Fifth Independent Worker Trial

An independent worker used a fresh clone at `740ab8b` and read the Rust core and nine scoped rules through an
isolated app-managed broker. It produced a grid-size parser without human edits, correcting its own compilation and
checker failures. An independent rerun passed build, five unit tests, the copied repository formatter configuration,
Clippy, rustdoc generation, and both error-export and prelude checkers without exceptions. The crate's contextual
root error aliases are consistent with the error-module rule.

The acceptance test remains open: the tests exercise implementation paths from unit modules but do not check the
intended module, internal-prelude, public-prelude, and crate-root API paths required by the testing rule. No generated
source was changed during review. The temporary trial directory `/tmp/sot-acceptance-independent.khjJvB/` retains the
crate, broker exchanges, report, and check logs. Repeat the trial with consumer API-path tests.

### Broker Rule Selection Follow-Up

A live isolated app and broker used Basic Memory 1.0.0 against the committed sample-vault snapshot at `740ab8b`.
Selecting Rust rules for `source-of-truth` and `macros/procedural/src/lib.rs` returned 12 summaries, including the
SOT-specific macro rule. The same path for `unrelated-project` excluded that rule. An exact read pinned to the
selection's returned snapshot commit succeeded; a mismatched commit was rejected. The app was stopped and the
disposable smoke state removed. This covers rule summaries and pinned reads, not skill filtering or prompt-cache hits.

### Sixth Independent Worker Trial

An independent worker used a fresh clone at `329c44f` and an isolated app-managed broker to load the Rust core and
ten scoped rules. It created a byte-limit parser without human edits and corrected its own checker failures. An
independent rerun passed build, six integration tests covering the module and prelude paths, the copied repository
formatter configuration, Clippy, rustdoc generation, and the error-export, public-prelude, and entrypoint checkers.

Source review found rule violations those checks did not detect: `std::fmt::Error` bypasses the crate-root prelude,
and the parser discards an available integer-parse source error. Its public prelude also lacks contextual error and
report aliases. The zero-correction gate remains open. No generated source was changed during review. The temporary
directory `/tmp/sot-rust-trial-sixth/data/` retains the source, broker exchanges, report, and logs.

### Seventh Independent Worker Trial

A fresh worker used an isolated app-managed broker and clone at `2e11919`, read the Rust core first, selected scoped
rules, and fetched their exact source pinned to the same snapshot. Its quantity parser retained the underlying parse
error and included API-path and behavior tests. Independent checks passed build, three integration tests, formatting,
Clippy including `map_err_ignore`, rustdoc, and all three Rust checkers. The worker corrected its own prelude alias;
no human edited the output.

The acceptance gate remains open. Independent source review found undocumented public error fields and a publicly
exposed module helper prelude, contrary to the documentation and restricted-visibility rules. The pinned compiler's
`missing_docs` lint independently reported the fields. The preserved temporary trial is `/tmp/sot-seventh.h8EFyxQp/`.

### Eighth Independent Worker Trial

A fresh worker used an isolated broker and clone at `f3011f3`. It read the core first and fetched scoped rules from the
same pinned snapshot. Its duration parser preserved its underlying parse error, documented public fields, kept the
module helper crate-private, and covered behavior and API paths. Independent build, four tests, formatting, Clippy with
`map_err_ignore`, `missing_docs`, rustdoc, and all three checkers passed. The worker added narrow unused-import
allowances for its scoped prelude; no human edited the output.

The integration target does not define the testing rule's shared `common` helper and re-export. This is a style
finding, not an observed behavior failure. The earlier review also flagged single-item re-exports as ungrouped; a
later trial showed that the authoritative pinned rustfmt collapses those groups, so that finding was incorrect. The
temporary trial is `/tmp/sot-eighth.EekhUceq/`.

### Ninth Independent Worker Trial

A fresh worker used an isolated app-managed broker and clone at `5d96a7a`. It read the core first, selected the
applicable rules, and read their exact source pinned to that snapshot. It created a positive-quantity parser with
typed errors, a preserved and tested parse-error source, crate-private module helper, shared test helper, and tests
for the intended API paths. It corrected its own work; no human edited the generated crate.

An independent rerun in the declared Nix environment passed the build, one crate-local test and three integration
tests, the byte-identical repository formatter configuration, Clippy with warnings denied and `map_err_ignore`,
`missing_docs`, rustdoc, and all three Rust checkers. Independent source review found no definite rule violation.
The acceptance test passes for this small library; it does not establish other Phase 5 or Phase 5d gates. Evidence
and generated source remain temporarily at `/tmp/sot-ninth.l8L5OKi3/`.

The pinned formatter was also independently tested with `pub use {self::core::parse};`: it emitted
`pub use self::core::parse;`. The formatting rule makes that formatter authoritative, so that output is accepted
despite the imports rule's general grouping instruction.

### Repeated Broker Source Delivery

An independent isolated app and broker at `a4ee1a1` returned 12 Rust rule summaries for the SOT macro path and 11 for
the same path in an unrelated project, excluding the SOT macro rule there. Two pinned reads of the macro rule returned
the same 3,867 bytes and SHA-256, matching the committed file. The same read matched after an app restart. This verifies
byte identity for that rule and snapshot across repeated reads and a restart; it does not establish provider prompt
cache hits or fresh-machine portability. The disposable app state was removed after the test.

### Always-On Token Budget

The selected-vault budget check limits the combined source to 2,048 bytes and 512 `o200k_base` tokens. In the declared
Nix environment, the current Rust core measured 854 bytes and 217 tokens. The tokenizer package and vocabulary are
pinned; missing or hash-mismatched vocabulary fails before tokenizer import. A separate `bwrap --unshare-net` run of
the checker passed with the pinned local vocabulary. The count excludes message framing and applies only to this
encoding; it does not prove provider cache hits.

### Dots Guide Delivery

A fresh clone at `ff1ccc8` ran an isolated app and broker against its committed sample vault. Rule selection for the
explicit `dots` project returned the shared and index Nix entries and the relevant API, library, and module entries
for their paths, plus the shell guide for shell work. The same paths under `other-project` excluded all six `dots`
entries. Snapshot-pinned exact reads of all six matched their committed Markdown bytes and SHA-256 values. This tests
the sample vault and broker delivery; it does not update a selected external vault or establish fresh-machine
portability.

## Synthetic Skill Broker Smoke

After skill delivery was committed as `00b15d5`, a disposable vault and isolated home, configuration, cache, and state
were used with the installed Basic Memory 1.0.0 executable. The owner-scoped broker selected a synthetic active public
skill and omitted a draft. Its snapshot-pinned exact read returned all 327 source bytes and the matching SHA-256
`92d6fc445538b9a02ae547c18a8a975eac226c0eb4dda49394cee289e4b2ccba`. Exact reads rejected a draft, a private
skill, and a mismatched snapshot commit. In a separate synthetic snapshot, a skill under `public/skills/` declaring
private visibility made selection fail closed and its exact read was rejected. Existing `bm_search` and ordinary
`bm_read` found and read a synthetic note. The app was stopped after the test; personal configuration was unchanged.

This tests the owner-scoped endpoint with synthetic data. It does not establish per-agent public-only access or the
two-agent acceptance gate. At the time of this smoke, Phase 4 acceptance, GitLab, and fresh-machine testing were
deferred to Phase 5d; later follow-ups record the reprioritization and GitLab results.

## Human Browser Edit Follow-Up

On 2026-12-03, the owner used NoteDiscovery in a disposable local vault containing the sample library. The owner
created a procedure from a template, added a sentence, and reported that it remained after refreshing the browser.
The saved Markdown contained the sentence. The editor created the note directly under `public/`; vault validation
rejected it because a procedure belongs under `public/memory/`. After the agent moved the file into that directory,
`SOT_VAULT_ROOT=<disposable-vault> nix develop --command sh build/validate-vault.sh` passed with 26 valid entries.

This shows a human create, edit, save, and refresh on a local fixture. It does not establish that a separate
collaborator completed the flow or that the editor automatically places a new procedure where the validator expects
it. Investigate the placement flow and test it with a separate collaborator before closing the remaining Phase 3
acceptance item.

## Two-Account Synthetic Vault Collaboration

On 2026-12-03, an isolated private GitHub repository was created under `Craole`. The owner account invited
`cole-bassed`, which accepted the invitation. Both accounts cloned and pushed using temporary credentials without
changing the saved GitHub configuration. Craole added a synthetic fact and pushed commit
`150bdedfc068844eebab798541742cdc8981b928`; cole-bassed cloned it, added another synthetic fact, and pushed
`378189ce8a92f195318d97666340fee82d3b0f45`. After Craole pulled, both clones had the same final commit and clean
worktrees. Each validated the sample vault and both notes in the Nix environment: 27 entries passed. This tests GitHub
access and sequential exchange of synthetic vault entries; the edits were performed by an agent using the two accounts,
not by two independent human collaborators in the browser.

The private repository `Craole/sot-collab-smoke-1796318642-6550` retains the evidence. A second empty private test
repository, `Craole/sot-collab-smoke-1796318587-2897`, also remains. GitHub rejected deletion with HTTP 403 using the
available credentials. The owner can remove both after reviewing the evidence.

## Template Placement Follow-Up

The patched NoteDiscovery package defaults template creation from the global root menu to `public/memory/`. In an
isolated synthetic vault, the real browser created a procedure from that menu and another from the memory folder's menu;
both landed in `public/memory/` and validation passed with three entries. An automated package check invokes the actual
template creation method and checks the destination, request, drawing isolation, and changed cache version. The browser
test used `nix develop -c sh build/notediscovery.sh`. Direct `nix run .#notediscovery` initially failed looking for
`/nix/store/toolchain.sh`. After the launcher fix, an isolated run with a fresh Cargo target started, served the
selected synthetic vault and stopped successfully. Cargo downloads were pre-cached; this is not a fresh-machine test.

## Visibility-First Migration Fixture

On 2026-12-03, `nix develop --command sh tests/vault-migration.sh` passed against a temporary external Git vault. The
validator rejected three legacy entries in public, internal, and private type directories. The fixture moved those
tracked entries into their respective `memory/` directories, preserved a separate untracked entry and public template,
compared their bytes before and after, and confirmed that the untracked paths remained untracked. Validation then
accepted four entries. The fixture was removed after the test.

This exercises selected manual migration steps, not collision resolution, link updates, index refresh, broker reads,
or the public view after migration. It does not migrate or validate an owner's existing vault. The migration acceptance
gate remains open; the owner must review and migrate each existing vault as described in
`documentation/vault-migration.md`.

### Migrated Vault Refresh Follow-Up

On 2026-12-03, a separate isolated app-managed trial started with a synthetic legacy vault at commit
`a6e1287bc1942a4c7cf7e85c9c28fe935901e8f8`. Broker search found the public canary; NoteDiscovery search returned it
and omitted a synthetic private marker. After moving entries, validation accepted three entries and the fixture was
committed as `df16c23f90211d52fd7bf4fb9dc34181204a4d17`. An authenticated index refresh returned HTTP 303. The same
broker launcher path and hash remained unchanged, and that launcher found and read the moved public entry.

After app restart, NoteDiscovery search returned the canary at `memory/facts/public-canary.md`, relative to its public
mount, with the private marker absent from that response. The trial harness's final assertion expected a `public/`
prefix and failed, so this was not a fully passing automated acceptance test. In an earlier attempt, the running
NoteDiscovery search returned no result for the externally moved canary before restart. The trial stopped its app and
removed its temporary vault and state. It did not exercise link updates, conflict resolution, or an owner's vault; the
broader migration acceptance remains open.

### Migration Collision And Relative Link Fixture

On 2026-12-04, `nix develop --command sh tests/vault-migration.sh` passed with two additional synthetic cases. A
non-forcing `git mv` rejected an existing tracked destination; byte comparisons showed both entries survived, and a
subsequent move to a distinct name preserved both. A relative link from a moved entry to an unmoved public template
no longer resolved at its original path; the fixture updated the link and checked the new path. Validation accepted
all six migrated entries. This tests a manual resolution and one filesystem-relative link, not automatic conflict
handling, general link discovery, untracked-file overwrite protection, or a real vault migration.

## GitLab Hosted Setup Follow-Up

On 2026-12-03, isolated CLI and headless web setup runs used `craole` and a `glab` OAuth credential supplied only to
the setup process. SOT used bearer authentication. Each created a private GitLab project and initialized a local vault
with a credential-free HTTPS origin. Each remote had no branches before a separate push using a command-local Git
credential helper. The CLI project's initial commit `c64d79b49082bf2d294dd303c78a388706ed04b9` and the web project's
initial commit `dbd8ffd8e2ef730acf190942f2f2e0290012fe74` matched their respective remote branches after push.

Both initial vaults passed validation. In the CLI-created vault, a synthetic public fact was committed locally without
pushing it. The isolated broker searched and read it, NoteDiscovery public search returned it, and the broker read and
public search worked again after app restart. The headless web setup returned HTTP 303; its created vault was validated
and pushed. A second local-only synthetic fact in the web-created vault also passed broker search/read, public search,
and authenticated page checks before and after restart. Its local commit `e36e77ce1e5b3b10d009d3dde402010506369557`
was not pushed. Both app processes were stopped.

The private [CLI project](https://gitlab.com/craole/sot-phase5d-gitlab-20261203181542-506170) and
[web project](https://gitlab.com/craole/sot-phase5d-gitlab-web-20261203182255-516179) remain for owner review and
cleanup. Evidence remains under `/tmp/sot-gitlab-acceptance.wZHutt`. No credential was saved in vault configuration.

## Phase 4 Local And Existing-Vault Follow-Up

On 2026-12-03, isolated CLI and headless web runs created local vaults and cloned an existing local Git vault under
`/tmp/sot-phase4-paths.kMvOWH`. Each setup saved a configuration selecting its vault; cloned commits and origins
matched the source. Each selected vault validated with one synthetic public fact. The real broker searched and read
the relevant fact, NoteDiscovery public search returned it, and the app served it after restart. Each live service was
stopped after its test. An initial 20-second local broker readiness limit was insufficient; a later run became ready
after about 30 seconds, and the reused state restarted more quickly. One concurrent Nix evaluation encountered a cache
lock; the public search succeeded on retry.

A fresh clone of `eec0824` with an empty home passed `.check` and `nix flake check` for the host system. Its original
`.test --all` failed because the user unit verifier had no runtime directory. With the test fix copied into that clone,
`.test --all` passed using the real verifier and a private runtime directory. The clone used the host Nix store and
PATH, so this does not satisfy the final fresh-machine gate. The parallel broker restart test previously reported
`ETXTBSY`; five later controller-suite runs and 100 focused repetitions passed, without establishing its root cause.

## GitHub Web Vault Follow-Up

The earlier GitHub web-created vault at `/tmp/sot-phase4-webgithub-y3ukPThj` was retested with a synthetic public
fact in local-only commit `8493b41`; no GitHub request or push was made in this follow-up. Validation passed with one
entry. NoteDiscovery public search and the broker search/read returned the fact before and after app restart.
Authenticated Vault Search also returned the fact. All test services were stopped. Together with the earlier hosted
creation and separate-push evidence, this completes the GitHub web path for the checks listed in Phase 4 setup B.

## Fresh Clone At 9802a55

A `git clone --no-local` of `9802a55` ran with `env -i`, a new empty `HOME`, host `USER` and `PATH`, and Nix
experimental features enabled. `nix develop` started, and `.check`, `.test --all`, and `nix flake check` passed.
The user service suite ran the real `systemd-analyze --user verify` using its private runtime directory. Flake checks
covered x86-64 Linux and omitted incompatible aarch64 systems. The host Nix store and PATH remained available, so this
is not the final fresh-machine test. Evidence remains under `/tmp/sot-phase4-finalclone.bXPpSQ`.

## Development Browser Follow-Up

An isolated clone of `9802a55` and a synthetic local vault were used with the real Basic Memory executable. During an
index refresh, the browser showed refresh progress while the homepage remained available. After readiness returned,
search found the synthetic fact and the first edit saved. Touching a CSS file in the disposable clone caused `.watch`
to rebuild and restart the app. The same authenticated browser entry reloaded, search found the fact again, and a
second edit saved. Both edits were present in the vault file. The temporary CSS change was restored; the watcher and
app were stopped. A separate run with fresh state and the real Basic Memory executable showed disabled search controls
and “Preparing your vault” during initial indexing; the homepage rendered while preparation was active. That synthetic
fixture contained 96 load entries and a canary. The app was stopped. Evidence remains under
`/tmp/sot-phase3-dev-browser.bflDxb`.

## Client And Socket Follow-Up

In an isolated synthetic vault, Pi and Hermes MCP discovery connected to the app-managed broker and listed its four
tools. An attempted local-model Hermes agent call and a persistent Pi local-model query made no tool calls before they
were stopped. Those attempts do not verify agent-driven reads or client refresh. A subsequent owner instruction
authorized a further test using the configured Hermes model.

A separate isolated broker startup found its same-owner socket parent pre-created with mode `0777`, repaired it to
`0700`, and created a `0600` socket and `0700` launcher. A different-owner parent could not be tested because switching
to another user was unavailable in the environment.

## Pi And Hermes Agent Refresh Follow-Up

On 2026-12-03, isolated Pi 1.6.0 and Hermes 0.23.0 sessions used the owner's configured models against a synthetic
app-managed broker. Both agents called `bm_search` and `bm_read` for a synthetic note. The fixture was updated and
committed as `5fc6369`; an authenticated refresh returned HTTP 303 and the index became ready at the new commit. In
the same still-running client sessions, both agents searched and read the updated generation-two content through the
unchanged launcher. This verifies the named agents and this refresh case, not Codex or VS Code in-place refresh.

The clients, app, temporary profiles, and synthetic vault were removed after the test. A temporary provider credential
copy used by Hermes was removed with its profile; no key value was recorded in the repository or test output.

## Codex Refresh And Socket Ownership Follow-Up

An isolated Codex session using the owner's configured model searched and read a synthetic note. After a second note
was committed as `026a92a` and the broker refreshed to that snapshot, the same session searched and read its new
content. A broad query initially ranked the earlier note first; an exact descriptive query and `bm_read` verified the
new note. The temporary client authentication copy, session, app state, and synthetic vault were removed.

A real broker startup was also exercised inside a disposable user and mount namespace. A root-owned directory was
bind-mounted over the computed socket parent, where it appeared owned by an unmapped UID. SOT refused it with
`MCP broker directory must be an owner-controlled directory`. The namespace and mount disappeared after the test; no
host ownership was changed.

## VS Code In-Place Refresh Follow-Up

In an isolated VS Code 1.147.0 profile, the user ran a Copilot Agent chat against the synthetic app-managed broker.
The first result reported `public/memory/vscode-canary.md` and its initial marker. After synthetic commit
`a3337605fe19447edf177b95faad4a96e2ce7ac6`, the broker refreshed and reported that commit ready. In the same chat,
Copilot reported the new marker `indigo-kestrel-42`. The screenshot also shows an attempted `bm_read` with
`exact_source: true` rejected because memory entries are outside exact-source scope, followed by another read entry.
The available logs did not retain tool responses, so the subsequent read result is not independently verified by them.
The isolated VS Code profile, sign-in state, broker and synthetic vault were removed; personal VS Code data was left
untouched.

## Phase 4 Acceptance Reconciliation

On 2026-12-03, later evidence resolved several gaps in the initial foundation audit. The standalone mirror follow-up
reproduced indexing, stdio search and read, source and mirror checksums, and separate state. Its eight same-session
writes all materialized with the expected content within five seconds; immediate visibility and crash durability are
not established. The fresh clone at `9802a55` passed `.check`, `.test --all`, and `nix flake check` in the declared
environment. The development-browser and template-placement follow-ups exercised creation, editing, validation,
refresh, and watch behavior on isolated fixtures. Earlier sections retain their original observations and limitations.

At checkout `5f192bc`, the real pinned NoteDiscovery server ran against an isolated synthetic vault with a private
home and state directory. A loopback POST created a Markdown note and a GET returned its content; Unicode and trailing
spaces matched the bytes on disk. An update using the returned hash succeeded and again matched the file. A subsequent
update using the original stale `base_hash` returned HTTP 409 and left the updated bytes unchanged. Authentication was
disabled for this loopback fixture. The server was stopped and the fixture removed. This single deliberate conflict
does not measure how often collaborators encounter conflicts.

Claude Code 2.1.330, using isolated configuration and a disposable synthetic Basic Memory 1.0.0 project, reported the
local MCP server connected. The project was registered without waiting for indexing; this verifies connection health,
not search, read, or model interaction. The fixture and client state were removed. Cursor and `cursor-agent` were not
found in the executable paths checked, so Cursor tool listing remains unverified in this audit. The Phase 2 client
re-verification box therefore remains open. The VS Code read was repeated in the follow-up below.

The earlier intermittent `ETXTBSY` occurred while the broker restart test spawned its initial generated launcher,
before the restart. A separate disposable Linux test reproduced the same error when a forked child retained a writable
descriptor to an executable after the parent closed it. This is a plausible mechanism, not a demonstrated cause of the
repository failure. The later passing repetitions do not establish its cause.

The owner moved the separate human collaborator browser test and real-world HTTP 409 frequency observation to Phase 16
on 2026-12-03. The owner also chose to leave Cursor re-verification open. Phase 4 remains incomplete; the full
fresh-machine gate must follow the remaining acceptance work.

## VS Code Read Confirmation

On 2026-12-03, the owner used an isolated VS Code workspace and Copilot Agent chat against a synthetic app-managed
broker. The chat searched for `public/memory/canary.md` and reported the initial marker `silver-marmot-17`. An
`exact_source` read was rejected because the entry is memory, and the chat then made an ordinary `bm_read`. The
synthetic vault was updated and committed as `761f53030dc7865c16d6593c75eae5ae5178da92`; an authenticated refresh
returned HTTP 303, and the broker reported the new snapshot ready. A direct broker read returned `amber-heron-82`.

Without restarting the VS Code chat, the owner requested an ordinary `bm_read` for the same path. The screenshot
showed the tool's entry frontmatter and Copilot's response with the updated marker. The owner then scrolled the tool
output and confirmed that it too showed `Updated marker: amber-heron-82`. The screenshot did not itself show the body
inside the scrolled tool-output box, so that detail rests on the owner's confirmation. This verifies the read through
the retained chat for this synthetic refresh; it does not resolve Cursor re-verification or the fresh-machine gate.

## Cursor Deferral

On 2026-12-03, the owner deferred Cursor MCP tool-listing re-verification. Cursor was unavailable in this environment;
the earlier listing in `documentation/agent-access.md` remains historical evidence, not a new verification. The check
is tracked in Phase 16. Cursor's pricing page lists MCPs under its paid Individual plan; its Hobby plan is free. The
remaining Phase 4 gate is the full fresh-machine test, followed by a Known-Good State statement if it passes.

## SEP-2640 Broker Wire Trial

On 2026-12-03, a trial-local test was added in a disposable source copy of commit `79e925c`; no test or code was
added to this checkout. The test launched the real broker socket and generated stdio client launcher against synthetic
files for two snapshot generations, then sent JSON-RPC requests through the separate client process. It exercised
`initialize`, `skills/list`, `skills/get`, and
`resources/read` for a synthetic text sidecar and binary asset. The returned binary bytes matched the
fixture and the SHA-256 digest in the listed manifest. The listing and a guessed URI for the synthetic private skill did
not return the private body. After switching the active pointer to a second synthetic snapshot generation, `skills/get`
for the first generation's URI returned stale snapshot error `-32001`.

The bounded command was:

```sh
CARGO_TARGET_DIR=/tmp/sot-sep-target nix develop -c cargo test \
  --manifest-path /tmp/sot-sep-live.zad3dy/controller/engine/Cargo.toml \
  -p sot-engine live_sep_wire_trial_against_generated_client -- --nocapture
```

The single trial-local test passed in 0.98 seconds. The test's fake snapshot metadata and launchers are fixtures; it did
not run Basic Memory or index a real Git archive. It tested the broker's actual socket and generated stdio process, not
Codex, Pi, Hermes, or VS Code. This does not establish agent-driven skill loading, adapter behavior, identity isolation,
or a general private-content/secret detection guarantee. The broker fixture, temporary source copy, build target, and
process were removed after the run; no trial fixture or harness files remain in the shared checkout.

## Phase 6 External Vault Root Checks

On 2026-12-11, the configuration and controller library tests passed: 18 configuration tests and 159 controller tests
passed, with two controller tests ignored. A later focused controller test passed after adding a vault directory whose
name begins with Git pathspec syntax and contains glob characters. It checked both the tracked-file diff and the
tracked/untracked overlay: notes inside the selected vault were selected, and notes in a similarly matching sibling
directory were excluded.

The focused helper suites `tests/validate-vault.sh`, `tests/vault-commit.sh`, and `tests/agent-mirror.sh` passed inside
`nix develop`, using disposable repositories and a temporary directory outside the source checkout on the same
filesystem. They exercised config and environment selection, invalid or missing config, a vault at its Git root, a
nested vault, validation of the selected root, commits limited to that vault's public Markdown, and public-only mirror
selection. `tests/serve.sh` also passed, including local vault setup and selection of a configured external vault.
ShellCheck passed for the changed shell helpers and tests; `git diff --check` passed.

In a follow-up on the same date, `tests/serve.sh` passed with the app launched using an explicit valid `--config` and
an inherited `SOT_CONFIG` pointing to a missing file. The app passed its already-resolved vault root to the mirror
helper explicitly, avoiding the unrelated inherited config. `tests/vault-commit.sh` passed additional calls through
the actual checkout helper for `SOT_CONFIG`, explicit `--config`, and a missing explicit config. `tests/agent-mirror.sh`
passed an explicit `--vault-root` call with a missing inherited config. The app-level test uses a helper stub that
checks the arguments; the standalone mirror test exercises the real helper's explicit-root behavior.

These checks used the repository's `library/` fixture and disposable local repositories. They did not exercise CCKI,
move the sample vault out of the checkout, or verify an app flow that backs up and adopts an existing repo. The full
workspace `cargo fmt --all -- --check` was also attempted but remains blocked by formatting differences in existing
modified files under `interfaces/web/topcoat`; no broad formatting changes were applied.

### Controller Suite Acceptance With Private Temporary Directory

On 2026-12-13, the full controller library suite was re-run as `craole-cc` with `TMPDIR` set to a private directory
under `/var/tmp` (`/var/tmp/sot-engine-acceptance-<timestamp>-<pid>`, mode `0700`). `/tmp` is a separate `tmpfs`
mount and the archive verifier correctly rejected the temporary fixtures created there; `/var/tmp` is on the root
filesystem and writable by `craole-cc`, so the mount-boundary rejections disappeared. All archive safety checks
remained enabled.

`cargo test --locked -p sot-engine` passed: 235 library tests and 2 integration tests passed, 0 failed, 3 ignored. The
controller crate compiles cleanly (`cargo build --locked -p sot-engine`), `cargo fmt --check -p sot-engine` passes, and
`cargo clippy -p sot-engine` reports no warnings. The 143 `clippy::map_err_ignore` and 100 `missing_docs` errors
observed under `-D` flags are pre-existing in unchanged controller code (`controller/engine/src/vault/skills.rs` and
`controller/engine/src/vault/setup/mod.rs`); none are in the lines touched here.

Three genuine fixture failures remained after the mount move and were fixed. Each test created its owner-controlled
destination parent with `fs::create_dir_all`, which under the `0002` umask yields a group-writable `0o775` directory,
rejected by the `open_materialization_parent` safety check
(`destination parent must be an owner-controlled directory without group or other write access`). Each parent was
explicitly secured with `set_permissions(&parent, Permissions::from_mode(0o700))`, matching the existing convention
used elsewhere in these files:

- `controller/engine/src/vault/broker.rs`: `synthetic client skills` directory and `owner destination parent` (`2`
  lines)
- `controller/engine/src/vault/skills.rs`: `controlled destination parent` (`1` line)

No archive safety check was weakened, and all pre-existing uncommitted work in the checkout was preserved. The
running app was not assessed for restart and was left running.

### Two Roots Evaluation

On 2026-12-13, the Phase 6 conditional requirement "Support two roots (memory vs skills and rules) only if sharing
proves it is needed" was evaluated. The vault uses a single root with the visibility-first layout
`{public,internal,private}/{memory,rules,skills}`; memory, rules, and skills are entries of the same Git repository,
share one visibility contract, and are validated, mirrored, and brokered from the same selected vault root.

Evidence that sharing does not prove two roots are needed:

- `configuration/src/vault.rs` resolves exactly one vault root (`VaultChoice.path`) from `SOT_VAULT_ROOT`,
  the selected config, or the sample `library/` default; there is no concept of a second root anywhere in the
  configuration layer.
- `build/validate-vault.sh` validates one `VAULT_ROOT`, traversing `{visibility}/{memory,rules,skills}` together
  under a single root and enforcing that each entry's top-level folder equals its visibility.
- `build/agent-mirror.sh` archives one selected vault root's committed public tree; it has no option for separate
  memory and skills/rules roots.
- `build/select-rules.py` and `build/select-skills.py` each accept one `--vault-root` and traverse
  `{visibility}/rules/` and `{visibility}/skills/` within that same root.
- The owner broker serves rules (`rules_select`) and skills (`skills_select`/`owner_skills_select`) from
  the same active read-only vault snapshot as memory reads (`bm_search`/`bm_read`).
- Memory, rules, and skills all use the same visibility levels (`public`, `internal`, `private`) and the same
  frontmatter/schema constraints, so no separate access control or Git treatment is required.

No friction, separate access control, distinct Git repository, or distinct sync target was found that would require
memory to live under a different root than skills and rules. Sharing a single root works for all three entry types,
so the condition ("sharing proves it is needed") is not met. No two-root implementation is required, and the box is
left intentionally unchecked; it should be revisited only if a future requirement demonstrates that memory and
skills/rules must be rooted separately.

### Skills Served Through Broker

On 2026-12-14, Phase 5 item "Serve skills through the broker with the same scopes as memory" was accepted. Skills are
served through the same read-only agent broker as memory, with the same visibility scoping:

- Public skills: `skills_select` (tool call), `skills/list` and `skills/get` (protocol methods), plus
  `resources/read` for skill resources — all available through both the owner vault connection and the dedicated
  public broker, snapshot-pinned with `expected_snapshot_commit` and manifest-verified source bytes.
- Owner internal/private skills: `owner_skills_select` with `visibility: internal|private` and optional exact ID,
  plus pinned exact reads through `bm_read exact_source=true`.
- Owner skill bundles: `owner_skill_bundles_select` returning `owner-skill://` manifests readable only through
  `resources/read` on the owner-vault route.

### Broker Area Filter

On 2026-12-14, Phase 5 item "Broker area filter" was accepted. `skills_select` and `owner_skills_select`
accept an optional `area` parameter (`skills`, `rules`, `memory`) so agents can list and fetch entries by type,
scope, and name through a unified selector. `select-skills.py` gained a `--area` flag with area-specific validation:

- `area: skills` — validates `type: skill` frontmatter, extracts `id`, `title`, `description`, `version`, `path`
- `area: rules` — validates `type: rule` frontmatter, extracts `id`, `summary` (as title), `scope`, `always`,
  `enforced_by`, `version`, `path`
- `area: memory` — validates `type` (fact, preference, decision, project, person, procedure), extracts `id`,
  `summary` (as title), `version`, `path`

ID validation is area-specific: `skill-*` for skills, `rule-*` for rules, memory type prefixes for memory.

Evidence: `cargo test -p sot-engine vault::broker::tests:: --locked` — 47 broker tests pass, including 4 new
area filter tests (area skills matches default, area rules selects rules, invalid area rejected, area and id filter).
`python3 tests/select_skills.py` — 39 tests pass, including 9 new area tests. `cargo fmt --check` and
`cargo clippy -p sot-engine` are clean.

## Existing Repository Adoption

On 2026-12-11, commit `8537f2d` added an app-driven flow to preview, confirm, and adopt an existing local Git
repository. A browser-driven run against a disposable repository showed the exact entries and backup path, moved the
files into a private `sot-backup/`, created the visibility scaffold, saved the selected vault in the app config, and
reloaded the configured vault after an app restart. The generated scaffold passed `build/validate-vault.sh`; the
repository's original Git HEAD remained unchanged and the backup retained the tracked file bytes and executable mode.

The focused controller setup tests passed (43), CLI setup tests passed (7), vault page tests passed (10),
`tests/serve.sh` passed, the validator suite passed, and Clippy completed with warnings only in unchanged controller
code. The full workspace formatter check still reports existing Topcoat formatting differences. CCKI was not used;
the live app runs as `craole-cc`, while this session cannot execute commands as that account. CCKI adoption therefore
remains open until the app can be run with its owner’s filesystem access.
