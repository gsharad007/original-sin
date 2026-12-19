#!/usr/bin/env bash
# usage: scripts/check/kani.sh (fails on a Kani proof harness of a crate at L4 that does not verify)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
[ -f Cargo.toml ] || { echo "skip: no Cargo.toml"; exit 0; }
mapfile -t crates < <(crates_at_least 4)
[ ${#crates[@]} -gt 0 ] || { echo "skip: no crate at L4 in quality/levels.txt"; exit 0; }
need cargo-kani
for crate in "${crates[@]}"; do
  cargo kani -p "$crate"
done
