FROM oven/bun:1.4.5-slim AS bun-source

FROM rust:1.99-trixie
ARG LARAVEL_CLI_VERSION=0.3.0
COPY --from=bun-source /usr/local/bin/bun /usr/local/bin/bun
RUN ln -s /usr/local/bin/bun /usr/local/bin/bunx \
 && rustup component add clippy rustfmt \
 && apt-get update \
 && apt-get install -y --no-install-recommends procps xz-utils \
 && rm -rf /var/lib/apt/lists/*
RUN curl -fsSL "https://github.com/laravel/cli-releases/releases/download/v${LARAVEL_CLI_VERSION}/laravel-cli-installer.sh" -o /tmp/install.sh \
 && LARAVEL_CLI_UNMANAGED_INSTALL=/usr/local/bin sh /tmp/install.sh \
 && rm /tmp/install.sh \
 && laravel --version
RUN CARGO_HOME=/tmp/cargo-install cargo install --locked --root /usr/local cargo-sweep \
 && rm -rf /tmp/cargo-install
RUN useradd --create-home --uid 1000 dev \
 && mkdir -p /app/node_modules /app/target /build /cargo /home/dev/.bun/install/cache \
 && chown -R dev:dev /app /build /cargo /home/dev
ENV CARGO_HOME=/cargo
ENV BUN_INSTALL_CACHE_DIR=/home/dev/.bun/install/cache
USER dev
WORKDIR /app
