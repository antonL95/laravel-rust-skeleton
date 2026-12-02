#!/usr/bin/env bash
set -euo pipefail

cargo fmt --check
cargo clippy --all-targets -- -D warnings
bun run types:check
bun run check
bun run build:ssr
cargo test
if command -v cargo-sweep >/dev/null 2>&1 && [ -d /build ]; then
    CARGO_TARGET_DIR=/build cargo-sweep sweep --maxsize 4GB /app
fi
