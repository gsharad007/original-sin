#!/usr/bin/env bash
# usage: scripts/check/machete.sh
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
[ -f Cargo.toml ] || { echo "skip: no Cargo.toml"; exit 0; }
cargo machete
