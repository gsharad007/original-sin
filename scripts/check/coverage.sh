#!/usr/bin/env bash
# usage: scripts/check/coverage.sh [--raise] (fails when line or branch coverage of the workspace tests falls under its floor in quality/coverage.txt, or is two points or more over it, so that what was gained is kept; --raise lifts the floors to what is measured)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
[ -f Cargo.toml ] || { echo "skip: no Cargo.toml"; exit 0; }
need cargo-llvm-cov jq
nightly=$(tr -d '[:space:]' < quality/nightly.txt)
rustup toolchain install "$nightly" --profile minimal --component llvm-tools-preview > /dev/null
report=$(mktemp)
trap 'rm -f "$report"' EXIT
cargo "+$nightly" llvm-cov --workspace --all-features --locked --branch --json --summary-only --output-path "$report"
bad=0 raised=""
while read -r measure floor; do
  [ -n "$measure" ] || continue
  [[ $measure =~ ^(lines|branches)$ && $floor =~ ^[0-9]+$ ]] || { echo "quality/coverage.txt: '$measure $floor' is not 'lines <n>' or 'branches <n>'"; bad=1; continue; }
  count=$(jq ".data[0].totals.$measure.count" "$report")
  percent=$(jq ".data[0].totals.$measure.percent" "$report")
  if [ "$count" -eq 0 ]; then
    echo "$measure: none to cover"
    raised+="$measure $floor"$'\n'
    continue
  fi
  raised+="$measure $(awk -v p="$percent" -v f="$floor" 'BEGIN { print (p < f ? f : int(p)) }')"$'\n'
  if awk -v p="$percent" -v f="$floor" 'BEGIN { exit !(p < f) }'; then
    echo "$measure coverage $percent% is under its floor of $floor% in quality/coverage.txt: test what is not covered"; bad=1
  elif [ "${1:-}" != "--raise" ] && awk -v p="$percent" -v f="$floor" 'BEGIN { exit !(p >= f + 2) }'; then
    echo "$measure coverage $percent% is well over its floor of $floor%: run scripts/check/coverage.sh --raise to lock it in"; bad=1
  else
    echo "$measure coverage $percent% (floor $floor%)"
  fi
done < quality/coverage.txt
[ "${1:-}" != "--raise" ] || printf '%s' "$raised" > quality/coverage.txt
exit $bad
