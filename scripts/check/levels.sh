#!/usr/bin/env bash
# usage: scripts/check/levels.sh (fails on a crate without a level in quality/levels.txt, or one missing what its level needs)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
[ -f Cargo.toml ] || { echo "skip: no Cargo.toml"; exit 0; }
bad=0
members=$(scripts/workspace.py crates)
while read -r name level; do
  [ -n "$name" ] || continue
  grep -q "^$name"$'\t' <<< "$members" || { echo "quality/levels.txt: $name is not a crate of the workspace"; bad=1; }
  [[ $level =~ ^L[0-4]$ ]] || { echo "quality/levels.txt: $name has level '$level', not L0..L4"; bad=1; }
done < quality/levels.txt
while IFS=$'\t' read -r name dir _ dev; do
  level=$(awk -v c="$name" '$1 == c { print $2 }' quality/levels.txt)
  [ -n "$level" ] || { echo "$name: no level: add '$name L0' (or higher) to quality/levels.txt"; bad=1; continue; }
  [[ $level =~ ^L[0-4]$ ]] || continue
  n=${level#L}
  if [ "$n" -ge 2 ]; then
    awk -v c="$name" '$1 == c { found = 1 } END { exit !found }' quality/mutants.txt || { echo "$name is $level: hold it in quality/mutants.txt"; bad=1; }
    [[ ",$dev," == *,proptest,* ]] || { echo "$name is $level: add proptest property tests of its contracts"; bad=1; }
  fi
  if [ "$n" -ge 3 ]; then
    [[ ",$dev," == *,loom,* || ",$dev," == *,shuttle,* ]] || { echo "$name is $level: model-check its concurrent paths with loom or shuttle"; bad=1; }
  fi
  if [ "$n" -ge 4 ]; then
    grep -rqs 'kani::proof' "$dir/src" || { echo "$name is L4: prove a named property with a #[kani::proof] harness"; bad=1; }
  fi
done <<< "$members"
exit $bad
