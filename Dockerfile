FROM docker.io/library/rust:1-slim-bookworm AS build

RUN apt-get update \
  && apt-get install -y --no-install-recommends build-essential ca-certificates curl git pkg-config libssl-dev \
  && rm -rf /var/lib/apt/lists/*

RUN rustup toolchain install nightly-2026-11-25 --profile minimal --component rustfmt rust-src clippy \
  && rustup default nightly-2026-11-25

WORKDIR /src
COPY . /src
RUN cargo build --release --locked -p sot-cli

FROM docker.io/library/python:3.13-slim-bookworm AS runtime

RUN apt-get update \
  && apt-get install -y --no-install-recommends bubblewrap ca-certificates git procps util-linux xdg-utils \
  && rm -rf /var/lib/apt/lists/*

RUN python3 -m venv /opt/sot/venv \
  && /opt/sot/venv/bin/pip install --no-cache-dir \
    basic-memory==1.0.0 \
    notediscovery==0.36.0 \
    ruamel.yaml==0.19.1 \
    tiktoken==0.12.0

WORKDIR /app
COPY --from=build /src/target/release/sot-cli /usr/local/bin/source-of-truth
COPY --from=build /src/build /app/build
COPY --from=build /src/assets /app/assets
COPY --from=build /src/configuration /app/configuration
COPY --from=build /src/controller /app/controller
COPY --from=build /src/interfaces /app/interfaces
COPY --from=build /src/macros /app/macros
COPY --from=build /src/documentation /app/documentation
COPY --from=build /src/Cargo.toml /app/Cargo.toml
COPY --from=build /src/Cargo.lock /app/Cargo.lock
COPY --from=build /src/library /seed/library

COPY docker-entrypoint.sh /usr/local/bin/docker-entrypoint
RUN chmod 0755 /usr/local/bin/docker-entrypoint

ENV SOT_DOCKER=1 \
  SOT_SERVER_PORT=4261 \
  SOT_LOCAL_ADDRESS=127.0.0.1 \
  SOT_LOCAL_PORT=4262 \
  SOT_VAULT_ROOT=/vault/library \
  SOT_VAULT_STATE_DIR=/state/vault-index \
  PRJ_CACHE=/state/cache \
  PRJ_ROOT=/app \
  PRJ_SCRIPTS=/app/build \
  SOT_BASIC_MEMORY=/opt/sot/venv/bin/basic-memory \
  PATH=/opt/sot/venv/bin:/usr/local/bin:/usr/bin:/bin

EXPOSE 4261 4262

ENTRYPOINT ["/usr/local/bin/docker-entrypoint"]
