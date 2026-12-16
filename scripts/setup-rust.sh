#!/usr/bin/env bash
# usage: scripts/setup-rust.sh (installs the toolchain rust-toolchain.toml pins)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
[ -f Cargo.toml ] || { echo "skip: no Cargo.toml"; exit 0; }
rustup toolchain install
