# ============================================================================
# DiagNode Server — Multi-stage Production Dockerfile (Rust Axum + SQLite)
# Also cross-compiles Windows diagnode-agent.exe so /download/diagnode-agent.exe
# and /install.ps1 work out-of-the-box from Portainer / Docker!
# ============================================================================
FROM rust:1-slim-bookworm AS builder

RUN apt-get update && apt-get install -y --no-install-recommends \
    pkg-config \
    gcc \
    libc6-dev \
    gcc-mingw-w64-x86-64 \
    && rm -rf /var/lib/apt/lists/*

RUN rustup target add x86_64-pc-windows-gnu

WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates

# 1. Build Linux server & Linux agent binaries
RUN cargo build --release -p diagnode-server -p diagnode-agent

# 2. Cross-compile Windows 64-bit client agent binary (.exe)
RUN cargo build --release --target x86_64-pc-windows-gnu -p diagnode-agent

# Runtime stage (minimal Debian slim with iputils-ping + openssh-client + sshpass for AP SSH reboot)
FROM debian:bookworm-slim AS runtime

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    iputils-ping \
    openssh-client \
    sshpass \
    && rm -rf /var/lib/apt/lists/*

WORKDIR /app
COPY --from=builder /app/target/release/diagnode-server /app/diagnode-server
COPY --from=builder /app/target/release/diagnode-agent /app/diagnode-agent-linux
COPY --from=builder /app/target/x86_64-pc-windows-gnu/release/diagnode-agent.exe /app/diagnode-agent.exe
COPY web /app/web

RUN mkdir -p /data

ENV DIAGNODE_BIND=0.0.0.0:8090
ENV DIAGNODE_DB=/data/diagnode.db
ENV DIAGNODE_WEB_DIR=/app/web
ENV DIAGNODE_AGENT_BIN=/app/diagnode-agent.exe
ENV DIAGNODE_AGENT_LINUX_BIN=/app/diagnode-agent-linux
ENV RUST_LOG=diagnode_server=info,tower_http=info

EXPOSE 8090

CMD ["/app/diagnode-server"]
