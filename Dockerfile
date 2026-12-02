FROM oven/bun:1.4.5-slim AS frontend-builder
WORKDIR /app
COPY package.json bun.lock bunfig.toml ./
RUN bun install --frozen-lockfile
COPY . .
ARG VITE_APP_NAME
ARG VITE_REVERB_APP_KEY
ARG VITE_REVERB_HOST
ARG VITE_REVERB_PORT
ARG VITE_REVERB_SCHEME
ENV VITE_APP_NAME=${VITE_APP_NAME} \
    VITE_REVERB_APP_KEY=${VITE_REVERB_APP_KEY} \
    VITE_REVERB_HOST=${VITE_REVERB_HOST} \
    VITE_REVERB_PORT=${VITE_REVERB_PORT} \
    VITE_REVERB_SCHEME=${VITE_REVERB_SCHEME}
RUN bun run build:ssr

FROM oven/bun:1.4.5-slim AS ssr-dependencies
WORKDIR /app
COPY package.json bun.lock bunfig.toml ./
RUN bun install --frozen-lockfile --production

FROM rust:1.99-trixie AS rust-builder
WORKDIR /app
ENV CARGO_BUILD_BUILD_DIR=/app/target
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/app/target \
    cargo build --release --locked \
 && cp target/release/laravel-rust-skeleton /laravel-rust-skeleton

FROM debian:trixie-slim AS app
RUN apt-get update \
 && apt-get install -y --no-install-recommends ca-certificates curl \
 && rm -rf /var/lib/apt/lists/* \
 && useradd --create-home --uid 1000 app
WORKDIR /app
COPY --from=rust-builder /laravel-rust-skeleton ./laravel-rust-skeleton
COPY --from=frontend-builder /app/public ./public
COPY --from=frontend-builder /app/bootstrap/ssr ./bootstrap/ssr
COPY resources/views ./resources/views
RUN mkdir -p storage/app storage/logs \
 && chown -R app:app storage
ENV APP_ENV=production \
    APP_DEBUG=false \
    SERVER_HOST=0.0.0.0 \
    SERVER_PORT=8000
USER app
EXPOSE 8000
CMD ["./laravel-rust-skeleton"]

FROM oven/bun:1.4.5-slim AS ssr
WORKDIR /app
COPY --from=ssr-dependencies /app/node_modules ./node_modules
COPY --from=frontend-builder /app/bootstrap/ssr ./bootstrap/ssr
COPY docker/ssr-entrypoint.mjs ./ssr-entrypoint.mjs
ENV NODE_ENV=production
USER bun
CMD ["bun", "ssr-entrypoint.mjs"]
