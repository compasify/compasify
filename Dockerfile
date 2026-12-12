# Stage 1: Build Vite/React frontend bundle
FROM node:24-bookworm-slim AS frontend
WORKDIR /app

ARG VITE_APP_NAME=Compasify
ARG VITE_REVERB_APP_KEY=compasify-key
ARG VITE_REVERB_HOST=localhost
ARG VITE_REVERB_PORT=8080
ARG VITE_REVERB_SCHEME=http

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
WORKDIR /app

RUN rustup update stable && rustup default stable && rustup target add wasm32-unknown-unknown
COPY --from=frontend /usr/local/bin/node /usr/local/bin/node

COPY Cargo.toml Cargo.lock build.rs ./
COPY crates ./crates
COPY src ./src
COPY database ./database
COPY resources ./resources
COPY --from=frontend /app/public ./public
COPY scripts/build-wasm.mjs ./scripts/

RUN --mount=type=cache,id=compasify-cargo-home,target=/var/cache/cargo \
    --mount=type=cache,id=compasify-wasm-target,target=/app/target-tests,sharing=locked \
    find crates -type f -exec touch {} + && \
    CARGO_HOME=/var/cache/cargo node scripts/build-wasm.mjs

# Refresh local source timestamps so Cargo detects older files restored by Docker's layer cache.
RUN --mount=type=cache,id=compasify-cargo-home,target=/var/cache/cargo \
    --mount=type=cache,id=compasify-cargo-target,target=/app/target,sharing=locked \
    touch build.rs && \
    find crates src database resources public -type f -exec touch {} + && \
    CARGO_HOME=/var/cache/cargo cargo build --release --bin compasify && \
    install -D -m 0755 target/release/compasify /out/compasify

# Stage 3: Minimal production runtime image
FROM debian:bookworm-slim AS runtime
RUN apt-get update && \
    apt-get install -y --no-install-recommends ca-certificates libssl3 curl && \
    rm -rf /var/lib/apt/lists/*

WORKDIR /app

COPY --from=builder /out/compasify /usr/local/bin/compasify
COPY --from=builder /app/public /app/public
COPY resources/views /app/resources/views

RUN mkdir -p /app/storage/app /app/storage/logs

ENV APP_ENV=production \
    APP_DEBUG=false \
    SERVER_HOST=0.0.0.0 \
    SERVER_PORT=8000

EXPOSE 8000 8080

CMD ["compasify"]
