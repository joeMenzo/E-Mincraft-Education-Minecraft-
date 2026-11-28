# syntax=docker/dockerfile:1.7
# Multi-stage Rust backend image for E-Minecraft (`emc-server`).
# Deploys to a container host (Fly.io / Render / Railway / Hetzner) — NOT Vercel.

FROM rust:1.85-bookworm AS builder
WORKDIR /app

# Cache Cargo workspace metadata first
COPY Cargo.toml Cargo.lock rust-toolchain.toml ./
COPY crates/core/Cargo.toml crates/core/Cargo.toml
COPY crates/pdf/Cargo.toml crates/pdf/Cargo.toml
COPY crates/worldgen/Cargo.toml crates/worldgen/Cargo.toml
COPY crates/pipeline/Cargo.toml crates/pipeline/Cargo.toml
COPY crates/server/Cargo.toml crates/server/Cargo.toml
COPY crates/client-engine/Cargo.toml crates/client-engine/Cargo.toml
COPY crates/client-worker/Cargo.toml crates/client-worker/Cargo.toml
COPY crates/client-export/Cargo.toml crates/client-export/Cargo.toml
COPY crates/client-app/Cargo.toml crates/client-app/Cargo.toml

# Copy workspace sources & OpenAPI contract embedded via include_str!
COPY docs/openapi.yaml docs/openapi.yaml
COPY crates crates

# Build only the server binary in release mode
RUN cargo build --release --locked -p emc-server --bin emc-server

FROM debian:bookworm-slim AS runtime
RUN apt-get update \
    && apt-get install -y --no-install-recommends \
        ca-certificates \
        curl \
        poppler-utils \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --create-home emc

WORKDIR /srv/emc
COPY --from=builder /app/target/release/emc-server /usr/local/bin/emc-server

USER emc
ENV EMC_BIND_ADDR=0.0.0.0:8080 \
    EMC_ENV=production \
    RUST_LOG=info,emc_server=info,emc_pipeline=info

EXPOSE 8080

HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD curl -fsS http://127.0.0.1:8080/healthz || exit 1

ENTRYPOINT ["/usr/local/bin/emc-server"]
