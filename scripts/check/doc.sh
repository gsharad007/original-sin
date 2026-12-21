#!/usr/bin/env bash
# usage: scripts/check/doc.sh (fails on any rustdoc warning or rustdoc lint, every feature on)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
[ -f Cargo.toml ] || { echo "skip: no Cargo.toml"; exit 0; }
RUSTDOCFLAGS="${RUSTDOCFLAGS:-} -D warnings -D rustdoc::all" cargo doc --workspace --no-deps --all-features --locked
