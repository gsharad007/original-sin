#!/usr/bin/env bash
# usage: scripts/check/mutants.sh [--shard k/n | --diff base | --report [time-limit [since]]] (the default and --diff fail on a missed mutant in what quality/mutants.txt holds, --diff in the changed lines alone; --report lists those missed in the rest and passes, with since only in the lines committed after that date)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
[ -f Cargo.toml ] || { echo "skip: no Cargo.toml"; exit 0; }
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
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
held=$(grep -v '^#' quality/mutants.txt || [ $? -eq 1 ])
whole=$(awk 'NF == 1 { print $1 }' <<< "$held")
files=$(awk 'NF == 2 { print $2 }' <<< "$held")
crate_dir() { scripts/workspace.py crates | awk -F'\t' -v c="$1" '$1 == c { print $2 }'; }
if [ "${1:-}" = "--diff" ]; then
  base=${2:-$(default_base)}
  git rev-parse --verify --quiet "$base^{commit}" > /dev/null || { echo "skip: base $base is not a commit (a new branch or a forced push); the deep job mutates every held crate"; exit 0; }
  fork=$(git merge-base "$base" HEAD) || { echo "skip: $base shares no history with HEAD; the deep job mutates every held crate"; exit 0; }
  specs=()
  for crate in $whole; do
    dir=$(crate_dir "$crate")
    [ -n "$dir" ] || { echo "quality/mutants.txt holds $crate, which is no crate of the workspace"; exit 1; }
    [ "$dir" != . ] || dir=""
    specs+=(":(glob)${dir:+$dir/}**/*.rs")
  done
  for file in $files; do
    [[ $file == */* ]] || file="**/$file"
    specs+=(":(glob)$file")
  done
  [ ${#specs[@]} -gt 0 ] || { echo "skip: no crate is held by mutation testing; the nightly --report lists what its tests miss"; exit 0; }
  mkdir -p target
  git diff "$fork" -- "${specs[@]}" > target/mutants.diff
  [ -s target/mutants.diff ] || { echo "skip: no held code changed since $base"; exit 0; }
  mutate --workspace --in-diff target/mutants.diff --output target/mutants
  exit
fi
if [ "${1:-}" = "--report" ]; then
  mkdir -p target
  left=()
  for crate in $whole; do
    dir=$(crate_dir "$crate")
    [ "$dir" != . ] || dir=""
    left+=(--exclude "${dir:+$dir/}**")
  done
  for file in $files; do left+=(--exclude "$file"); done
  within=()
  if [ -n "${3:-}" ]; then
    since=$(git rev-list -1 --before="$3" HEAD)
    [ -n "$since" ] || { echo "skip: no commit from before $3"; exit 0; }
    git diff "$since" HEAD -- '*.rs' > target/mutants-report.diff
    [ -s target/mutants-report.diff ] || { echo "skip: no code changed since $3"; exit 0; }
    within=(--in-diff target/mutants-report.diff)
  fi
  status=0
  timeout "${2:-0}" cargo mutants --no-shuffle --workspace "${left[@]}" "${within[@]}" --output target/mutants-report || status=$?
  case $status in
    124) echo "stopped at the time limit of $2: the list is partial" ;;
    0 | 2 | 3) ;;
    *) exit "$status" ;;
  esac
  missed=target/mutants-report/mutants.out/missed.txt
  [ ! -s "$missed" ] || { echo "survivors, not held, so nothing fails:"; cat "$missed"; }
  exit 0
fi
shard=()
if [ "${1:-}" = "--shard" ]; then shard=(--shard "$2"); fi
mapfile -t crates < <(awk 'NF { print $1 }' <<< "$held" | sort -u)
[ ${#crates[@]} -gt 0 ] || { echo "skip: quality/mutants.txt holds no crate yet; one at L2 or above goes there"; exit 0; }
for crate in "${crates[@]}"; do
  only=()
  awk -v c="$crate" '$1 == c && NF == 1 { found = 1 } END { exit !found }' <<< "$held" ||
    mapfile -t only < <(awk -v c="$crate" '$1 == c && NF == 2 { print "--file"; print $2 }' <<< "$held")
  mutate -p "$crate" "${only[@]}" "${shard[@]}" --output "target/mutants-$crate"
done
