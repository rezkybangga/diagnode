# ============================================================================
# DiagNode Server — Multi-stage Production Dockerfile (Rust Axum + SQLite)
# ============================================================================
FROM rust:1-slim-bookworm AS builder

RUN apt-get update && apt-get install -y --no-install-recommends \
    pkg-config \
    gcc \
    libc6-dev \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates

RUN cargo build --release -p diagnode-server

# Runtime stage (minimal Debian slim with iputils-ping for live Ping console)
FROM debian:bookworm-slim AS runtime

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    iputils-ping \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app
COPY --from=builder /app/target/release/diagnode-server /app/diagnode-server
COPY web /app/web

RUN mkdir -p /data

ENV DIAGNODE_BIND=0.0.0.0:8090
ENV DIAGNODE_DB=/data/diagnode.db
ENV DIAGNODE_WEB_DIR=/app/web
ENV RUST_LOG=diagnode_server=info,tower_http=info

EXPOSE 8090

CMD ["/app/diagnode-server"]
