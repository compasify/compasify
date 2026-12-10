# Stage 1: Build Vite/React frontend bundle
FROM node:24-alpine AS frontend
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

RUN rustup update stable && rustup default stable

COPY Cargo.toml Cargo.lock build.rs ./
COPY crates ./crates
COPY src ./src
COPY database ./database
COPY resources ./resources
COPY --from=frontend /app/public ./public

RUN cargo build --release --bin compasify

# Stage 3: Minimal production runtime image
FROM debian:bookworm-slim AS runtime
RUN apt-get update && \
    apt-get install -y --no-install-recommends ca-certificates libssl3 curl && \
    rm -rf /var/lib/apt/lists/*

WORKDIR /app

COPY --from=builder /app/target/release/compasify /usr/local/bin/compasify
COPY --from=frontend /app/public /app/public
COPY resources/views /app/resources/views

RUN mkdir -p /app/storage/app /app/storage/logs

ENV APP_ENV=production \
    APP_DEBUG=false \
    SERVER_HOST=0.0.0.0 \
    SERVER_PORT=8000

EXPOSE 8000 8080

CMD ["compasify"]
