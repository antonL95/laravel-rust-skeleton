FROM node:26-trixie-slim AS node-source

FROM rust:1.99-trixie
ARG LARAVEL_CLI_VERSION=0.3.0
COPY --from=node-source /usr/local/bin/node /usr/local/bin/node
COPY --from=node-source /usr/local/lib/node_modules /usr/local/lib/node_modules
RUN ln -s ../lib/node_modules/npm/bin/npm-cli.js /usr/local/bin/npm \
 && ln -s ../lib/node_modules/npm/bin/npx-cli.js /usr/local/bin/npx \
 && rustup component add clippy rustfmt \
 && apt-get update \
 && apt-get install -y --no-install-recommends procps xz-utils \
 && rm -rf /var/lib/apt/lists/*
RUN curl -fsSL "https://github.com/laravel/cli-releases/releases/download/v${LARAVEL_CLI_VERSION}/laravel-cli-installer.sh" -o /tmp/install.sh \
 && LARAVEL_CLI_UNMANAGED_INSTALL=/usr/local/bin sh /tmp/install.sh \
 && rm /tmp/install.sh \
 && laravel --version
RUN useradd --create-home --uid 1000 dev \
 && mkdir -p /app/node_modules /app/target /build /cargo /home/dev/.npm \
 && chown -R dev:dev /app /build /cargo /home/dev
ENV CARGO_HOME=/cargo
USER dev
WORKDIR /app
