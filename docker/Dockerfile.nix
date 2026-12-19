# docker/Dockerfile.nix — run the repo's pinned nix devshell inside a container.
# Issue #24: no nix (and no root) needed on the docker host; the nix closure
# lives in image layers and is cached by the daemon between runs.
#
# Build from the repo root:
#   docker build -f docker/Dockerfile.nix .
#
# v1 gate scope (verified green 2026-12-15 via the issue #24 lane):
#   - cargo check --workspace --locked  (full-workspace compile portability)
#   - cargo test -p web-topcoat -p xtask --locked
# Excluded until fixed upstream: check-rust-api (issue #22), the two documented
# host-env engine test failures (bwrap, TIKTOKEN_CACHE_DIR).
FROM nixos/nix:latest

# flakes + nix-command for `nix develop`
RUN mkdir -p ~/.config/nix && \
    echo "experimental-features = nix-command flakes" > ~/.config/nix/nix.conf

WORKDIR /src

# Fresh-clone context: everything the devshell needs, nothing else.
COPY . .

# flake.lock pins the toolchain (rust-overlay, nightly-2026-11-25).
# Layer 1: closure download + full-workspace check (the portability signal).
RUN nix develop --command cargo check --workspace --locked
# Layer 2: the fast green test gates.
RUN nix develop --command cargo test -p web-topcoat -p xtask --locked
