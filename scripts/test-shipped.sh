#!/usr/bin/env bash
# usage: scripts/test-shipped.sh (runs the tests of the crates that copy, back up, keep and export files, built as a release is; all the others would take over an hour to link so on Windows)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
need cargo-nextest
cargo nextest run --release --locked --all-features -p sin-engine -p sin-backup -p sin-library -p sin-output
