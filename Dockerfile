# syntax=docker/dockerfile:1.7

# ------------------------------------------------------------------------------
# Stage 1: Build embedded web UI with Bun + Vite
# ------------------------------------------------------------------------------
FROM oven/bun:1-debian AS web-builder
WORKDIR /build/web

COPY web/package.json web/bun.lock ./
RUN bun install --frozen-lockfile

COPY web/ ./
RUN bun run build

# ------------------------------------------------------------------------------
# Stage 2: Build single static Rust release binary embedding web/dist
# ------------------------------------------------------------------------------
FROM rust:1-bookworm AS server-builder
WORKDIR /build

RUN apt-get update && apt-get install -y --no-install-recommends \
    pkg-config \
    libssl-dev \
    && rm -rf /var/lib/apt/lists/*

# Place built web assets where server's embed macro expects ../web/dist
COPY --from=web-builder /build/web/dist /build/web/dist
COPY Cargo.toml Cargo.lock /build/
COPY crates/ /build/crates/
COPY server/ /build/server/

# The release profile already strips the binary.
RUN cargo build --release --locked -p bopfin-server --bin bopfin

# ------------------------------------------------------------------------------
# Stage 3: Minimal runtime image with FFmpeg + optional VAAPI hardware drivers
# ------------------------------------------------------------------------------
FROM debian:bookworm-slim AS runtime

ARG INSTALL_VAAPI=true

RUN apt-get update && apt-get install -y --no-install-recommends \
    ca-certificates \
    curl \
    ffmpeg \
    vainfo \
    mesa-va-drivers \
    && if [ "$INSTALL_VAAPI" = "true" ] && [ "$(dpkg --print-architecture)" = "amd64" ]; then \
         apt-get install -y --no-install-recommends intel-media-va-driver || true; \
       fi \
    && rm -rf /var/lib/apt/lists/*

# Create non-root bopfin user and add hardware-accel device groups
RUN groupadd -f render \
    && groupadd -f video \
    && useradd --system --uid 10001 --no-create-home --home-dir /data --shell /usr/sbin/nologin bopfin \
    && usermod -aG render,video bopfin \
    && mkdir -p /data \
    && chown -R bopfin:bopfin /data \
    && chmod 0700 /data

COPY --from=server-builder /build/target/release/bopfin /usr/local/bin/bopfin

ENV BOPFIN_HOST=0.0.0.0 \
    BOPFIN_PORT=8096 \
    BOPFIN_DATA_DIR=/data \
    RUST_LOG=info

EXPOSE 8096
VOLUME ["/data"]

USER bopfin
WORKDIR /data

HEALTHCHECK --interval=30s --timeout=5s --start-period=10s --retries=3 \
    CMD curl -fsS "http://127.0.0.1:${BOPFIN_PORT}/api/v1/system/status" >/dev/null || exit 1

ENTRYPOINT ["/usr/local/bin/bopfin", "serve"]
