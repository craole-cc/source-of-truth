FROM docker.io/library/rust:1-slim-bookworm AS build

RUN apt-get update \
  && apt-get install -y --no-install-recommends build-essential ca-certificates curl git pkg-config libssl-dev \
  && rm -rf /var/lib/apt/lists/*

RUN rustup toolchain install nightly-2026-11-25 --profile minimal --component rustfmt --component rust-src --component clippy \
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
    git+https://github.com/gamosoft/NoteDiscovery@v0.36.0 \
    ruamel.yaml==0.19.1 \
    tiktoken==0.12.0 \
  && cd /tmp && git clone --depth 1 --branch v0.36.0 https://github.com/gamosoft/NoteDiscovery.git \
  && cp -r /tmp/NoteDiscovery/frontend /opt/sot/venv/lib/python3.13/site-packages/frontend \
  && cp -r /tmp/NoteDiscovery/themes /opt/sot/venv/lib/python3.13/site-packages/themes \
  && cp -r /tmp/NoteDiscovery/locales /opt/sot/venv/lib/python3.13/site-packages/locales \
  && cp /tmp/NoteDiscovery/config.yaml /opt/sot/venv/lib/python3.13/site-packages/config.yaml \
  && cp /tmp/NoteDiscovery/VERSION /opt/sot/venv/lib/python3.13/site-packages/VERSION \
  && /opt/sot/venv/bin/python /tmp/NoteDiscovery/scripts/vendor_assets.py --dest /opt/sot/venv/lib/python3.13/site-packages/frontend/vendor \
  && rm -rf /tmp/NoteDiscovery

WORKDIR /app
COPY --from=build /src/target/release/sot-cli /usr/local/bin/source-of-truth
COPY --from=build /src/build /app/build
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
  HF_HOME=/opt/sot/models \
  PATH=/opt/sot/venv/bin:/usr/local/bin:/usr/bin:/bin

EXPOSE 4261 4262

ENTRYPOINT ["/usr/local/bin/docker-entrypoint"]
