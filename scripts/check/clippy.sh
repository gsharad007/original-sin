#!/usr/bin/env bash
# usage: scripts/check/clippy.sh
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
[ -f Cargo.toml ] || { echo "skip: no Cargo.toml"; exit 0; }
cargo clippy --workspace --all-targets --all-features --locked -- -D warnings
cargo clippy --workspace --lib --bins --all-features --locked -- -D warnings \
  -D clippy::unwrap_used -D clippy::too_many_lines -D clippy::excessive_nesting
