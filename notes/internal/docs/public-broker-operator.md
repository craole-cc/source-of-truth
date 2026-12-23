---
id: procedure-public-broker-operator
type: procedure
title: Public Broker Operator Guide
created: 2026-12-15
modified: 2026-12-15
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [documentation]
---

# Public Broker Operator Guide

The Linux CLI can run a dedicated public broker from explicitly selected inputs. This is an opt-in endpoint; the normal
application vault service still owns its separate full-vault broker. The public broker verifies a Git snapshot and uses
a fresh Basic Memory state. It does not authenticate agents, isolate processes running as the same user, or inject
secrets. Use it only where the surrounding process boundary and operator-selected inputs are trusted.

## Stage A Public Generation

Run `build/prepare-public-generation.sh` with `--repository`, `--commit` (full commit ID), `--vault`
(repository-relative vault path), `--parent` (output parent), `--git`, and `--verifier` passed as absolute paths. Run
it in the declared Nix environment. `--verifier` must name an existing absolute path; verification runs in-process
and the argument is retained for operator-contract compatibility. The output parent must be outside the repository and
must not contain it. The launcher forwards to the `prepare-public-generation` engine binary
(`cargo run -p engine --bin prepare-public-generation -- ...`). The stager prints JSON containing
`generation`, `source`, `mirror`, `manifest`, and `commit`. It retains a failed generation for diagnosis; do not reuse a
failed or quarantined mirror. The generated `serve-mcp.sh` is a non-executable snapshot marker, not a session launcher.
The owner selects and trusts the repository and commit; verification proves correspondence to those inputs, not
approval.

## Supply The Runtime Configuration

Create a regular JSON file containing exactly the fields below. All paths must be absolute. The CLI rejects symlinks,
non-regular files, unknown fields, and files larger than 64 KiB. It does not search the environment for missing paths or
fall back to the owner-vault session.

| Fields | Value |
| --- | --- |
| `repository`, `commit`, `vault` | The same repository, full commit ID, and repository-relative vault path used by the stager. |
| `source`, `mirror`, `manifest` | The corresponding paths returned by the stager. |
| `broker_state` | A dedicated path outside and non-overlapping with the other configured inputs. |
| `verifier_python`, `git`, `resource_root`, `verifier_home` | Trusted verifier Python, Git executable, checkout containing the fixed `build/` helpers, and a separate existing verifier home. |
| `runtime_python`, `basic_memory`, `model_cache`, `bubblewrap` | The pinned Basic Memory runtime, executable, model cache, and Bubblewrap executable. |
| `unshare`, `mount`, `umount` | Explicit executables used by the namespace supervisor. |
| `closure` | The `store-paths` file from the flake's `public-broker-runtime-closure` package. |
| `state` | An existing, empty, dedicated private directory for Basic Memory state. |
| `runtime_config` | A fresh, unused absolute file path for the fixed helper configuration. |

The source and mirror are separate; the broker revalidates their manifest and builds its own index. The operator must
provide the trusted runtime paths and keep the repository, resources, and state stable. The runtime closure does not
include the operator's Git, verifier home, or namespace executables; those remain explicit inputs.

## Start And Stop

Run `nix develop -c cargo run -p sot-cli -- --public-broker /absolute/path/to/public-broker.json`. On readiness, the CLI
prints the executable stdio client path. Configure an agent to use that path as its MCP command. The CLI owns the public
broker until SIGINT or SIGTERM, then waits for confirmed normal shutdown. If the accept task exits, the CLI attempts
cleanup and reports the failure. A startup or shutdown error may retain state for diagnosis; do not assume escaped
processes have been terminated after an unconfirmed cleanup.

This CLI starts one pinned generation. Refresh and reconnect are available on the controller API but are not exposed by
this command; stop it and prepare fresh state and a fresh runtime config for another generation. The integration fixture
`tests/public-broker-cli-guarded-probe.py` exercises startup, a pinned synthetic skill read, private companion denial,
and SIGTERM shutdown with no personal vault data. Set `SOT_PHASE5_BUNDLE_AGENTS=1` for the optional Pi and Claude
materialized-sidecar read trial; it uses local Ollama and explicit read prompts.
