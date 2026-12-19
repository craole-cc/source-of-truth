---
id: procedure-sandbox-container-lane
type: procedure
title: Sandbox Container Lane
created: 2026-12-15
modified: 2026-12-15
author: manual
source_tool: manual
visibility: internal
lifecycle: active
tags: [sandbox, containers, podman, tailscale]
---

# Sandbox Container Lane

Run the repo's build/test gates on the always-on server `theoracle` (arm64, rootless podman 5.7.0)
from an ephemeral Arena sandbox that has no nix, no root, and no persisted toolchain. Issue #24.
v1 scope: **build/test gates only** — no live dev-server binds, no preview port-forwarding.

Why this shape: a fresh-context upload (tar minus `target/` and `.git`) sidesteps bind-mount path
mismatch entirely, the transport is an ssh local-forward over the tailnet (nothing listens on
exposed TCP), and the nix closure lives in image layers cached by the server's podman between runs.
`docker/Dockerfile.nix` is the gate definition; this file is the lane around it.

## Components and where they live

| Component | Location | Persists across sessions? |
|---|---|---|
| docker static CLI 28.3.3 | `~/.local/bin/docker` | No — snapshot-excluded, redownload |
| tailscale + tailscaled 1.84.0 | `~/.local/bin/tailscale`, `~/.local/bin/tailscaled` | No — snapshot-excluded, redownload |
| Dedicated lane ssh key | `~/.docker-lane-key` (+ `.pub`) | Yes — never the platform `~/.ssh` |
| ssh known_hosts for the server | `~/.lane-known-hosts` | Yes |
| tailscale state, auth key, logs | `~/.tailscale/` (`tailscaled.state`, `authkey` mode 600, `daemon.log`) | Yes — state holds the login; do not wipe |
| podman socket forward | `~/.podman.sock` (unix; live ssh process holds it) | No — restart per session |
| Gate definition | `docker/Dockerfile.nix` (in repo) | Yes |
| Server socket | `craole-cc@100.76.128.70` → `/run/user/1002/podman/podman.sock` (MagicDNS `theoracle.deer-iguana.ts.net`) | Always on |

The tailscale auth key file is untagged key material issued for this lane. It is **never** echoed,
committed, or written into vault entries; roll it after the lane is retired or if it may have leaked.

## Bootstrap (fresh session)

1. **Probe first**: `command -v docker` and `command -v tailscaled` — install only what is missing.

2. **Binaries** (URLs verified HTTP 200, 2026-12-15; x86_64 sandbox — swap `x86_64`→`aarch64` and
   `amd64`→`arm64` on arm hosts):

   ```sh
   curl -sL -o /tmp/docker.tgz https://download.docker.com/linux/static/stable/x86_64/docker-28.3.3.tgz
   tar xzf /tmp/docker.tgz -C /tmp docker/docker
   install -m 755 /tmp/docker/docker "$HOME/.local/bin/docker"

   curl -sL -o /tmp/ts.tgz https://pkgs.tailscale.com/stable/tailscale_1.84.0_amd64.tgz
   tar xzf /tmp/ts.tgz -C /tmp
   install -m 755 /tmp/tailscale_1.84.0_amd64/tailscale /tmp/tailscale_1.84.0_amd64/tailscaled "$HOME/.local/bin/"
   ```

   The default shell PATH lacks `~/.local/bin` (and `~/.cargo/bin`) — export both prefixes on every
   command; `command not found` under `set -e` is this trap, not a missing file.

3. **ssh key**: use `~/.docker-lane-key`. Only if it is gone:
   `ssh-keygen -t ed25519 -N '' -f "$HOME/.docker-lane-key" -C arena-agent-docker-lane`.

4. **tailscaled** — start as a background process with exactly these env knobs; both are required in
   this sandbox and their absence is the two historical stalls (do not re-diagnose):

   ```sh
   TS_ASSUME_NETWORK_UP_FOR_TEST=1 \
   AWS_LAMBDA_FUNCTION_NAME=arena-sandbox AWS_LAMBDA_FUNCTION_VERSION=1 \
   AWS_LAMBDA_INITIALIZATION_TYPE=sandbox AWS_LAMBDA_RUNTIME_API=127.0.0.1:9001 \
   "$HOME/.local/bin/tailscaled" -verbose=2 -debug=127.0.0.1:6062 \
     --tun=userspace-networking --socks5-server=localhost:1055 \
     --state="$HOME/.tailscale/tailscaled.state" --socket="$HOME/.tailscale/tailscaled.sock" \
     --port=0 >> "$HOME/.tailscale/daemon.log" 2>&1
   ```

   `TS_ASSUME_NETWORK_UP_FOR_TEST=1` bypasses the control-client pause gate; the four `AWS_LAMBDA_*`
   values make netmon accept the sandbox's link-local eth0 as a usable address. Keep the tested
   1.84.0 binaries.

5. **Login**: `"$HOME/.local/bin/tailscale" --socket="$HOME/.tailscale/tailscaled.sock" up
   --accept-dns=false --hostname=arena-sandbox --authkey="$(cat "$HOME/.tailscale/authkey")"`.
   **Always pass the stored auth key** — never "first time only". The key file (mode 600, reusable +
   ephemeral + 90-day, untagged) survives in `~/.tailscale/`, but the session does not: an ephemeral
   purge (sandbox pause, network blip, daemon restart) invalidates `tailscaled.state`, and a plain
   `up` then falls back to an interactive approval URL (lesson 2026-12-15: the recovery `up` without
   the key cost exactly that). Proven zero-click: `tailscale logout`, then the command above rejoins
   with rc=0 and no URL. Judge health by `tailscale status` (BackendState Running) and the daemon log
   — never by `up` timing alone. The client's `~/.config` may be a root-owned regular file;
   `tailscale ssh` breaks on it, which does not matter: **the lane uses plain ssh**. Do not revisit
   tailnet ACLs — ssh access was resolved by registering the sandbox as an untagged device (Plan C).

6. **Socket forward** (background/long-lived process):

   ```sh
   rm -f "$HOME/.podman.sock"
   ssh -N -o ProxyCommand="socat - SOCKS5-CONNECT:localhost:1055:100.76.128.70:22" \
       -o IdentitiesOnly=yes -i "$HOME/.docker-lane-key" \
       -o UserKnownHostsFile="$HOME/.lane-known-hosts" -o StrictHostKeyChecking=accept-new \
       -o ExitOnForwardFailure=yes -o ServerAliveInterval=30 -o ConnectTimeout=15 \
       -L "$HOME/.podman.sock:/run/user/1002/podman/podman.sock" \
       craole-cc@100.76.128.70
   ```

7. **Verify the lane**:

   ```sh
   DOCKER_HOST="unix://$HOME/.podman.sock" docker version   # Server: Podman 5.7.0, linux/arm64
   DOCKER_HOST="unix://$HOME/.podman.sock" docker run --rm hello-world
   ```

## Run the gate

1. **Fresh-clone context** (multi-GB `target/` and git metadata never leave the sandbox):

   ```sh
   rm -rf /tmp/buildctx && mkdir -p /tmp/buildctx
   tar -C "${PRJ_ROOT:?}" --exclude=./target --exclude=./.git -cf - . | tar -xf - -C /tmp/buildctx
   ```

2. **Build**:

   ```sh
   DOCKER_HOST="unix://$HOME/.podman.sock" \
     docker build -f "$PRJ_ROOT/docker/Dockerfile.nix" -t nix-gate /tmp/buildctx
   ```

3. **Green = exit 0** with `Successfully built <sha>`; the log must show
   `Finished dev profile … cargo check` and every `test result: ok … 0 failed`.
   Verified end-to-end 2026-12-15: check 1m52s, test compile 4m15s, all suites green,
   image `sot-nix-gate` 8.59 GB (nix closure + check/test artifacts).

Timing expectations: after each RUN step the build goes **silent while podman commits the layer**
(a multi-GB `target/` — minutes, not a hang; confirm with `ps` on the server showing `storage-untar`).
The shellHook prints `fatal: not a git repository` and `/build/print.sh: No such file` because the
context excludes `.git` (git-derived `PRJ_ROOT` collapses) — cosmetic, gates run regardless.

## Second portability target (verified 2026-12-15)

The same lane builds the repo's runtime image through compose — issue #24's second portability test:

```sh
# one-time per session: the static docker CLI ships without compose
mkdir -p "$HOME/.docker/cli-plugins"
curl -sL -o "$HOME/.docker/cli-plugins/docker-compose" https://github.com/docker/compose/releases/download/v5.8.1/docker-compose-linux-x86_64
chmod +x "$HOME/.docker/cli-plugins/docker-compose"

DOCKER_HOST="unix://$HOME/.podman.sock" docker compose -f compose.yaml build
```

Green 2026-12-15: context 2.2 MB (`.dockerignore` keeps `target/` out), `rust:1-slim-bookworm`
pulls arm64, rustup installs `nightly-2026-11-25-aarch64` (same rustc `739adecd4` as the gate),
`cargo build --release` 5m14s, then `python:3.13-slim` with pip + NoteDiscovery v0.36.0 and its
vendor assets fetched server-side — image `source-of-truth-app:latest` (`d70a4fb4ce67`). Compose
v5.8.1 falls back to the classic builder (no buildx plugin); the Dockerfile needs no BuildKit
features. Runtime (`up`) stays out of v1 scope.

## Teardown

- Stop the socket forward (kill the ssh process) and `pkill -x tailscaled`. Both restart next session.
- `~/.tailscale/tailscaled.state` keeps the login — never wipe it; the auth key file stays mode 600.
- Server-side, images accumulate (`sot-nix-gate` ≈ 8.6 GB): prune with the server's podman when disk
  matters. Nothing else is left running on the server.
