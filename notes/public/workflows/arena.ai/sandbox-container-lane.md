---
id: procedure-arena-sandbox-container-lane
type: procedure
title: Arena.ai sandbox container lane
created: 2026-12-19
modified: 2026-12-19
author: manual
source_tool: manual
visibility: public
lifecycle: active
tags: [arena, sandbox, containers, docker, podman, tailscale, workflows]
summary: Drive a remote container stack from an ephemeral agent sandbox — no root, no public exposure — by bridging a userspace Tailscale node to the host's container socket.
---

# Arena.ai sandbox container lane

## Purpose

Agent sandboxes (Arena.ai and similar ephemeral Linux boxes) ship without a
container daemon and without root, while the workload belongs on your own
host. This procedure bridges the two: a userspace Tailscale node inside the
sandbox reaches the host over the tailnet, signs in with a dedicated key, and
drives the host's Podman (or Docker) socket through an SSH forward so ordinary
`docker compose` commands work from the sandbox.

Nothing is exposed publicly at any step. Every listener binds loopback or the
tailnet, and the only browser credential is the app's own one-use entry link.

## Topology

```text
+----------------- sandbox -------------------+          +--------------- host ----------------+
|                                             |          |                                    |
|  toolchain in ~/.local/bin                  |          |  Podman (or Docker), rootless      |
|    docker (static CLI)                      |          |    user socket, e.g.               |
|    docker-compose (cli plugin)              |          |    $XDG_RUNTIME_DIR/podman/        |
|    socat, tailscale                         |          |    podman.sock                     |
|                                             |          |        ^                           |
|  tailscaled (userspace-networking)          |          |        |                           |
|    --socks5-server=localhost:1055           |          |        |                           |
|          |                                  |          |        |                           |
|  ssh  ProxyCommand: socat -> SOCKS5 ------- | -------- | ->   sshd (:22 on tailnet)         |
|  ssh -N -L ./podman.sock:<host podman.sock> | -------- | ->   container socket              |
|    DOCKER_HOST=unix://$PWD/podman.sock      |          |                                    |
+---------------------------------------------+          +------------------------------------+
```

## Prerequisites

Sandbox side (all user-space, no root):

- `docker` — the static CLI release. It does **not** bundle Compose.
- `docker-compose` — the Compose plugin binary, placed at
  `~/.docker/cli-plugins/docker-compose` so `docker compose` finds it.
- `socat` — for the SSH `ProxyCommand` through the SOCKS proxy.
- `tailscale` — the standalone binary.
- A dedicated lane key pair for host login (for example `~/.lane/key` and
  `~/.lane/key.pub`), with the public half authorized on the host. Keep the
  private key mode `0600`.

Host side:

- Podman 5.x or Docker, rootless, with the user socket enabled
  (`systemctl --user enable --now podman.socket` or equivalent).
- `sshd` reachable over the tailnet.
- Tailscale enrolled. Prepare a reusable auth key and store it in the sandbox
  (for example at `~/.tailscale/authkey`, mode `0600`) — this is what makes
  reconnection zero-approval (step 3).

## Procedure

### 1. Provision the sandbox toolchain

Download each binary release into `~/.local/bin` (or `~/.docker/cli-plugins`
for Compose). Non-interactive shells (CI, `ssh host 'cmd'`) will not have this
on `PATH`; export `PATH="$HOME/.local/bin:$PATH"` per invocation.

### 2. Run a userspace Tailscale node

Sandboxes usually block TUN devices, so run `tailscaled` in userspace mode
with its own state directory and a SOCKS5 listener:

```sh
tailscaled \
  --tun=userspace-networking \
  --socks5-server=localhost:1055 \
  --state=$HOME/.tailscale/tailscaled.state \
  --socket=$HOME/.tailscale/tailscaled.sock \
  --port=0
```

Healthy output reports the node `Running` with UDP available. Port 1055 is
arbitrary; pick one and keep it.

### 3. Authenticate with the stored key

```sh
tailscale up --accept-dns=false --authkey="$(cat "$HOME/.tailscale/authkey")"
```

Always pass the stored key, even for the first connection. This is the
zero-approval loop: no console click, no printed login URL. Rules that keep it
working:

- Never wipe `tailscaled.state`; the node identity lives there.
- Never run `tailscale login` from a non-interactive shell — it blocks waiting
  for a URL nobody can see. Surface URLs with `tailscale up` or
  `tailscale status` instead.
- If the sandbox is ephemeral, the auth key outlives it. Re-run step 2 and
  step 3 in the new sandbox and the lane is back.

### 4. SSH through the SOCKS proxy

```sh
ssh -i ~/.lane/key \
  -o UserKnownHostsFile=$HOME/.lane/known_hosts \
  -o "ProxyCommand=socat - SOCKS5-CONNECT:localhost:1055:<host-tailnet-ip>:22" \
  <user>@<host-tailnet-ip> '<command>'
```

Use a dedicated `known_hosts` file so sandbox churn does not pollute the real
one. One-shot SSH like this keeps working even when the container socket
forward is down — it is the recovery path for everything else.

### 5. Forward the container socket

```sh
ssh -N -i ~/.lane/key \
  -o UserKnownHostsFile=$HOME/.lane/known_hosts \
  -o "ProxyCommand=socat - SOCKS5-CONNECT:localhost:1055:<host-tailnet-ip>:22" \
  -L $PWD/podman.sock:<host-podman-socket-path> &
export DOCKER_HOST=unix://$PWD/podman.sock
docker version   # client + server sections both populated = lane is up
```

Compose works against Podman's Docker-compatible API. The forward is
per-session: re-establish it after any sandbox restart.

### 6. Drive Compose

```sh
docker compose up --build -d
docker compose logs --tail 50
docker compose down
```

Gotchas learned the hard way:

- **Build context hygiene.** If the build dies with
  `error from sender: open ...: permission denied`, a runtime state directory
  is inside the build context. Exclude `.local/`, `.cache/`, and data caches
  in `.dockerignore`; they are regenerated at runtime and must never ship in
  the image.
- **Port conflicts.** A native dev run of the same app may already hold the
  service ports. Check `ss -ltnp` and the process list before `up`; stop the
  native run first.
- **What updates when.** A container seeds its copy of the vault/content once,
  at image build. `git pull` on the host does not flow into a running
  container — use `up --build` for any content or code change. A native run,
  by contrast, picks up new and changed vault files within seconds of
  `git pull` (the notes listing refreshes live), while full-text search may
  lag until the service re-indexes; only compiled code needs a binary rebuild.

### 7. Reach the app (entry mechanics)

The stack prints a one-use bootstrap URL at startup (a `/_open/<token>` link).
It expires roughly 90 seconds after printing and exchanges itself for the
session cookie. Browse the exact base URL it prints — if that is
`http://127.0.0.1:4262`, use `127.0.0.1`, never `localhost`, because the host
check is an exact string match. When the link expires, restart the stack for a
fresh one; the same link never reissues.

## Health and recovery

- A single `SOCKS5 server error 1: general SOCKS server failure` is
  transient — retry once.
- Persistent failures (three in a row, ping timeouts, `UDP: false`, peer
  stuck `active; relay`) mean the data plane is degraded. Recover:
  1. Capture the daemon's exact arguments and environment from
     `/proc/<pid>/cmdline` and `/proc/<pid>/environ` before touching it.
  2. Stop and restart `tailscaled` with the identical command line.
  3. Re-authenticate per step 3. With the stored key this is still
     zero-approval.
- `tailscale nc <host> <port>` exiting 0 with zero bytes proves nothing; trust
  the SSH one-shot and `docker version` instead.
- The SSH one-shot and the socket forward die separately. If `docker version`
  fails but plain SSH works, only the forward needs re-establishing (step 5).

## Teardown and hygiene

- `docker compose down`, kill the socket forward, stop `tailscaled`.
- Keep key material at mode `0600` and inside dot-directories in the home
  directory; nothing else in the lane stores credentials.
- No step binds a public address: the SOCKS listener, the socket forward, and
  the app itself all sit on loopback or the tailnet.

## Related entries

- `internal/docs/sandbox-container-lane.md` — this same procedure with the
  host-specific values filled in.
- `internal/docs/schema.md` — the vault entry schema.
