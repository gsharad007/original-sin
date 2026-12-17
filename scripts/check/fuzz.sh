#!/usr/bin/env bash
# usage: scripts/check/fuzz.sh [seconds] (fails on a crash in any fuzz target within the seconds given each, default 60, or a fuzz/ with no targets; quality/fuzz.txt adds flags and environment per target)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
[ -d fuzz ] || { echo "skip: no fuzz/"; exit 0; }
nightly=$(tr -d '[:space:]' < quality/nightly.txt)
seconds=${1:-60}
rustup toolchain install "$nightly" --profile minimal > /dev/null
cd fuzz
listed=$(cargo "+$nightly" fuzz list)
[ -n "$listed" ] || { echo "fuzz/ has no targets: add one with cargo fuzz add, or remove fuzz/"; exit 1; }
mapfile -t targets <<< "$listed"
for target in "${targets[@]}"; do
  build=() run=() vars=()
  if [ -f ../quality/fuzz.txt ]; then
    mapfile -t fields < <(awk -F'\t' -v t="$target" '$1 == t { print $2; print $3; print $4 }' ../quality/fuzz.txt)
    read -ra build <<< "${fields[0]:-}"
    read -ra run <<< "${fields[1]:-}"
    read -ra vars <<< "${fields[2]:-}"
  fi
  # WHY: libFuzzer writes what it finds into the first corpus, so the tracked seeds stay as committed
  mkdir -p "target/corpus/$target"
  corpora=("target/corpus/$target")
  [ ! -d "corpus/$target" ] || corpora+=("corpus/$target")
  env "${vars[@]}" cargo "+$nightly" fuzz run "${build[@]}" --target x86_64-unknown-linux-gnu "$target" "${corpora[@]}" -- -max_total_time="$seconds" "${run[@]}"
done
