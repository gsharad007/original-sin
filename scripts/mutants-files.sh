#!/usr/bin/env bash
# usage: scripts/mutants-files.sh [--unit] [--re regex]... crate out-name jobs file...
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
unit=() only=()
while [ $# -gt 0 ]; do
  case $1 in
    --unit) unit=(-- --lib --bins); shift ;;
    --re) only+=(--re "$2"); shift 2 ;;
    *) break ;;
  esac
done
[ $# -ge 4 ] || { echo "usage: scripts/mutants-files.sh [--unit] [--re regex]... crate out-name jobs file..."; exit 2; }
crate=$1 out=target/$2 jobs=$3
pgrep -f cargo-mutants > /dev/null || rm -rf "${TMPDIR:-/tmp}"/cargo-mutants-*.tmp
shift 3
args=()
for file in "$@"; do args+=(--file "$file"); done
nice cargo mutants -p "$crate" --no-shuffle -j "$jobs" "${args[@]}" "${only[@]}" --output "$out" "${unit[@]}" > "$out.log" 2>&1 || status=$?
case ${status:-0} in
  0 | 2 | 3) scripts/mutants-status.py "$out" ;;
  *) echo "cargo mutants failed with status $status: see $out.log"; exit "$status" ;;
esac
