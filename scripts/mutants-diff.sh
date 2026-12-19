#!/usr/bin/env bash
# usage: scripts/mutants-diff.sh [--unit] [--re regex]... [--survivors target/<run>] base|file.diff out-name jobs
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
unit=() only=()
while [ $# -gt 0 ]; do
  case $1 in
    --unit) unit=(-- --lib --bins); shift ;;
    --re) only+=(--re "$2"); shift 2 ;;
    --survivors)
      while read -r missed; do
        only+=(--re "^$(printf '%s' "$missed" | sed 's/[][\.*^$+?(){}|]/\\&/g')\$")
      done < "$2/mutants.out/missed.txt"
      shift 2 ;;
    *) break ;;
  esac
done
[ $# -eq 3 ] || { echo "usage: scripts/mutants-diff.sh [--unit] [--re regex]... [--survivors target/<run>] base|file.diff out-name jobs"; exit 2; }
case $2 in */*) echo "out-name is a bare name: the run goes to target/<out-name>"; exit 2 ;; esac
base=$1 out=target/$2 jobs=$3
pgrep -f cargo-mutants > /dev/null || rm -rf "${TMPDIR:-/tmp}"/cargo-mutants-*.tmp
mkdir -p target
# WHY: each job builds its own copy of the workspace; a full disk fails mutants as errors, not misses
free=$(df -Pk target | awk 'NR == 2 { print int($4 / 1048576) }')
[ "$free" -ge $((jobs * 6)) ] || { echo "only ${free}G free: $jobs jobs want $((jobs * 6))G; clear target/ or use fewer jobs"; exit 2; }
if [ -f "$base" ]; then cp "$base" "$out.diff"; else git diff "$base" -- '*.rs' > "$out.diff"; fi
nice cargo mutants --workspace --no-shuffle -j "$jobs" --in-diff "$out.diff" "${only[@]}" --output "$out" "${unit[@]}" > "$out.log" 2>&1 || status=$?
case ${status:-0} in
  0 | 2 | 3) scripts/mutants-status.py "$out" ;;
  *) echo "cargo mutants failed with status $status: see $out.log"; exit "$status" ;;
esac
