FROM docker.io/library/rust:1-slim-bookworm AS build

RUN apt-get update \
  && apt-get install -y --no-install-recommends build-essential ca-certificates curl git pkg-config libssl-dev \
  && rm -rf /var/lib/apt/lists/*

RUN rustup toolchain install nightly-2026-11-25 --profile minimal --component rustfmt --component rust-src --component clippy \
  && rustup default nightly-2026-11-25

WORKDIR /src
COPY . /src
ARG APP_BUILD_REVISION=
RUN APP_BUILD_REVISION="${APP_BUILD_REVISION}" cargo build --release --locked -p cli -p xtask --bin cli --bin docker-entrypoint

FROM docker.io/library/python:3.13-slim-trixie AS runtime

RUN apt-get update \
  && apt-get install -y --no-install-recommends bubblewrap ca-certificates git procps socat util-linux xdg-utils \
  && rm -rf /var/lib/apt/lists/*

RUN python3 -m venv /opt/app/venv \
  && /opt/app/venv/bin/pip install --no-cache-dir \
    basic-memory==1.0.0 \
    git+https://github.com/gamosoft/NoteDiscovery@v0.36.0 \
    ruamel.yaml==0.19.1 \
    tiktoken==0.12.0 \
  && cd /tmp && git clone --depth 1 --branch v0.36.0 https://github.com/gamosoft/NoteDiscovery.git \
  && cp -r /tmp/NoteDiscovery/frontend /opt/app/venv/lib/python3.13/site-packages/frontend \
  && cp -r /tmp/NoteDiscovery/themes /opt/app/venv/lib/python3.13/site-packages/themes \
  && cp -r /tmp/NoteDiscovery/locales /opt/app/venv/lib/python3.13/site-packages/locales \
  && cp /tmp/NoteDiscovery/config.yaml /opt/app/venv/lib/python3.13/site-packages/config.yaml \
  && cp /tmp/NoteDiscovery/VERSION /opt/app/venv/lib/python3.13/site-packages/VERSION \
  && /opt/app/venv/bin/python /tmp/NoteDiscovery/scripts/vendor_assets.py --dest /opt/app/venv/lib/python3.13/site-packages/frontend/vendor \
  && rm -rf /tmp/NoteDiscovery

WORKDIR /app
COPY --from=build /src/target/release/cli /usr/local/bin/app
COPY --from=build /src/build /app/build
COPY --from=build /src/notes /seed/notes

COPY --from=build /src/target/release/docker-entrypoint /usr/local/bin/docker-entrypoint

ENV APP_DOCKER=1 \
  APP_SERVER_PORT=4261 \
  APP_LOCAL_ADDRESS=127.0.0.1 \
  APP_LOCAL_PORT=4262 \
  APP_VAULT_STATE_DIR=/state/vault-index \
  PRJ_CACHE=/state/cache \
  PRJ_ROOT=/app \
  PRJ_SCRIPTS=/app/build \
  APP_BASIC_MEMORY=/opt/app/venv/bin/basic-memory \
  HF_HOME=/opt/app/models \
  PATH=/opt/app/venv/bin:/usr/local/bin:/usr/bin:/bin

EXPOSE 4261 4262

ENTRYPOINT ["/usr/local/bin/docker-entrypoint"]
