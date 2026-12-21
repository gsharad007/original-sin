#!/usr/bin/env bash
# usage: scripts/check/miri.sh (fails on undefined behaviour Miri finds in the unit tests of a crate at L1 or above)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
[ -f Cargo.toml ] || { echo "skip: no Cargo.toml"; exit 0; }
mapfile -t crates < <(crates_at_least 1)
[ ${#crates[@]} -gt 0 ] || { echo "skip: no crate at L1 or above in quality/levels.txt"; exit 0; }
nightly=$(tr -d '[:space:]' < quality/nightly.txt)
rustup toolchain install "$nightly" --profile minimal --component miri,rust-src > /dev/null
for crate in "${crates[@]}"; do
  cargo "+$nightly" miri test -p "$crate" --lib --locked
done
