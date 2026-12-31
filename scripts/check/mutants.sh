#!/usr/bin/env bash
# usage: scripts/check/mutants.sh [--shard k/n] [--diff base]
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
[ -f Cargo.toml ] || { echo "skip: no Cargo.toml"; exit 0; }
mutate() {
  local status=0 missed="${*: -1}/mutants.out/missed.txt"
  cargo mutants --no-shuffle "$@" || status=$?
  # WHY: one timeout makes the status 3 whatever else was missed, so the list of the missed decides
  case $status in
    2 | 3) [ ! -s "$missed" ] || { echo "the tests missed the mutants in $missed: write a test that fails on each"; return 2; } ;;
  esac
  [ "$status" -eq 3 ] && [ -f "$missed" ] && { echo "timeouts only: a mutant that hangs the tests is caught"; status=0; }
  return "$status"
}
shard=()
# WHY: dealt out one by one, as mutants of one slow crate would else all fall to one shard
if [ "${1:-}" = "--shard" ]; then shard=(--sharding round-robin --shard "$2"); shift 2; fi
if [ "${1:-}" = "--diff" ]; then
  base=${2:-origin/main}
  git rev-parse --verify --quiet "$base^{commit}" > /dev/null || { echo "skip: base $base is not a commit (a new branch or a forced push); the deep job mutates every held crate"; exit 0; }
  mkdir -p target
  git diff "$base" -- '*.rs' ':!vendor' > target/mutants.diff
  mutate --workspace --in-diff target/mutants.diff "${shard[@]}" --output target/mutants
  exit
fi
held=$(grep -v '^#' quality/mutants.txt || [ $? -eq 1 ])
mapfile -t crates < <(awk 'NF { print $1 }' <<< "$held" | sort -u)
[ ${#crates[@]} -gt 0 ] || { echo "skip: quality/mutants.txt holds no crate yet; one at L2 or above goes there"; exit 0; }
for crate in "${crates[@]}"; do
  files=()
  awk -v c="$crate" '$1 == c && NF == 1 { found = 1 } END { exit !found }' <<< "$held" ||
    mapfile -t files < <(awk -v c="$crate" '$1 == c && NF == 2 { print "--file"; print $2 }' <<< "$held")
  mutate -p "$crate" "${files[@]}" "${shard[@]}" --output "target/mutants-$crate"
done
