#!/usr/bin/env bash
set -euo pipefail

cargo fmt --check
cargo clippy --all-targets -- -D warnings
bun run types:check
bun run check
bun run build:ssr
cargo test
