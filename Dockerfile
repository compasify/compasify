# Stage 1: Build Vite/React frontend bundle
FROM node:24-bookworm-slim AS frontend
WORKDIR /app

ARG VITE_APP_NAME=Compasify
ARG VITE_REVERB_APP_KEY=compasify-key
# Left empty, browsers reach Reverb at the address of the page they loaded.
ARG VITE_REVERB_HOST=
ARG VITE_REVERB_PORT=
ARG VITE_REVERB_SCHEME=

ENV VITE_APP_NAME=${VITE_APP_NAME} \
    VITE_REVERB_APP_KEY=${VITE_REVERB_APP_KEY} \
    VITE_REVERB_HOST=${VITE_REVERB_HOST} \
    VITE_REVERB_PORT=${VITE_REVERB_PORT} \
    VITE_REVERB_SCHEME=${VITE_REVERB_SCHEME}

COPY package.json package-lock.json ./
RUN npm ci

COPY vite.config.* tsconfig.json ./
COPY resources ./resources
COPY public ./public
RUN npm run build

# Stage 2: Build Rust single-binary application
FROM rust:bookworm AS builder
ARG NATIVE_APPS=all
WORKDIR /app

RUN rustup update stable && rustup default stable && rustup target add wasm32-unknown-unknown
COPY --from=frontend /usr/local/bin/node /usr/local/bin/node

COPY Cargo.toml Cargo.lock build.rs ./
COPY crates ./crates
COPY apps/compasify-cli ./apps/compasify-cli
COPY src ./src
COPY database ./database
COPY resources ./resources
COPY --from=frontend /app/public ./public
COPY scripts/build-wasm.mjs scripts/native-apps-sync.mjs scripts/native-app-bundles.mjs ./scripts/

# Workspace membership and local path edges may change when dropping in an
# app or switching to native-only. Resolve those edges before locked builds.
RUN --mount=type=cache,id=compasify-cargo-home,target=/var/cache/cargo \
    export CARGO_HOME=/var/cache/cargo && node scripts/native-apps-sync.mjs && \
    cargo tree --depth 0 -p native-apps && mkdir -p /out/packaging/unsigned

RUN --mount=type=cache,id=compasify-cargo-home,target=/var/cache/cargo \
    --mount=type=cache,id=compasify-wasm-target,target=/app/target-tests,sharing=locked \
    find crates -type f -exec touch {} + && \
    CARGO_HOME=/var/cache/cargo node scripts/build-wasm.mjs

# Refresh local source timestamps so Cargo detects older files restored by Docker's layer cache.
RUN --mount=type=cache,id=compasify-cargo-home,target=/var/cache/cargo \
    --mount=type=cache,id=compasify-cargo-target,target=/app/target,sharing=locked \
    touch build.rs && \
    find crates src database resources public -type f -exec touch {} + && \
    CARGO_HOME=/var/cache/cargo cargo build --locked --release --bin compasify && \
    install -D -m 0755 target/release/compasify /out/compasify

# Self-builds default to all. Release builds use --build-arg NATIVE_APPS=native-only.
# Build unsigned app packages WITHOUT signing material or network access in the guest.
RUN --mount=type=cache,id=compasify-cargo-home,target=/var/cache/cargo \
    --mount=type=cache,id=compasify-cargo-target,target=/app/target,sharing=locked \
    if [ "$NATIVE_APPS" = native-only ]; then \
        export CARGO_HOME=/var/cache/cargo RUSTUP_TOOLCHAIN=1.99.1 && rustup toolchain install 1.99.1 --profile minimal --target wasm32-wasip2 && \
        cargo fetch --locked --target wasm32-wasip2 && \
        cargo build --locked --release -p compasify-cli && \
        install -m 0755 target/release/compasify-cli /out/packaging/compasify-cli && \
        node scripts/native-app-bundles.mjs prepare /out/packaging /out/packaging/compasify-cli; \
    fi

# No app source, Cargo build, network, or private key in a layer. Only the release
# pipeline on reviewed source may supply the two BuildKit secret mounts. Invalidate
# this stage on signer rotation (--no-cache-filter signer).
FROM rust:bookworm AS signer
WORKDIR /packaging
COPY --from=frontend /usr/local/bin/node /usr/local/bin/node
COPY --from=builder /out/packaging/ ./
COPY scripts/native-apps-sync.mjs scripts/native-app-bundles.mjs ./scripts/
RUN --network=none --mount=type=secret,id=compasify-publisher-key \
    --mount=type=secret,id=compasify-publisher-public \
    node scripts/native-app-bundles.mjs sign . ./compasify-cli \
        /run/secrets/compasify-publisher-key /run/secrets/compasify-publisher-public

# Stage 4: Minimal production runtime image
FROM debian:bookworm-slim AS runtime
RUN apt-get update && \
    apt-get install -y --no-install-recommends ca-certificates libssl3 curl && \
    rm -rf /var/lib/apt/lists/* && \
    useradd --uid 10001 --create-home --shell /usr/sbin/nologin compasify

WORKDIR /app

COPY --from=builder /out/compasify /usr/local/bin/compasify
COPY --from=signer /packaging/bundled-apps/ /app/bundled-apps/
COPY --from=builder /app/public /app/public
COPY resources/views /app/resources/views

# A new named volume copies this ownership, so the unprivileged user can write to it.
RUN mkdir -p /app/storage/app /app/storage/logs && chown -R compasify:compasify /app/storage

ENV APP_ENV=production \
    APP_DEBUG=false \
    SERVER_HOST=0.0.0.0 \
    SERVER_PORT=8000

EXPOSE 8000 8080

USER compasify

CMD ["compasify"]
