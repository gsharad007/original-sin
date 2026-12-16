#!/usr/bin/env bash
# usage: scripts/check/reproducible.sh (fails when two clean release builds of a workspace binary differ)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
[ -f Cargo.toml ] || { echo "skip: no Cargo.toml"; exit 0; }
mapfile -t bins < <(scripts/workspace.py bins)
[ ${#bins[@]} -gt 0 ] || { echo "skip: no binaries in the workspace"; exit 0; }
out=target/reproducible
declare -A first
bad=0
for round in 1 2; do
  rm -rf "$out"
  cargo build --release --workspace --locked --target-dir "$out" --quiet
  for bin in "${bins[@]}"; do
    exe=$out/release/$bin
    [ -f "$exe" ] || exe=$exe.exe
    sum=$(sha256sum < "$exe")
    if [ "$round" -eq 1 ]; then first[$bin]=$sum; elif [ "${first[$bin]}" != "$sum" ]; then echo "$bin: two clean release builds differ"; bad=1; fi
  done
done
exit $bad
