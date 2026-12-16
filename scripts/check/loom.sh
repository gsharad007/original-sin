#!/usr/bin/env bash
# usage: scripts/check/loom.sh (fails on a loom model test of a crate at L3 or above, or such a crate with no cfg(loom) test)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
[ -f Cargo.toml ] || { echo "skip: no Cargo.toml"; exit 0; }
mapfile -t crates < <(crates_at_least 3)
[ ${#crates[@]} -gt 0 ] || { echo "skip: no crate at L3 or above in quality/levels.txt"; exit 0; }
bad=0
for crate in "${crates[@]}"; do
  grep -rqs 'cfg(loom)' "$(crate_dir "$crate")" || { echo "$crate: no #[cfg(loom)] model test"; bad=1; continue; }
  RUSTFLAGS="--cfg loom" cargo test -p "$crate" --release --lib --locked --target-dir target/loom || bad=1
done
exit $bad
