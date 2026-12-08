#!/usr/bin/env bash
set -euo pipefail

baseline=$(tr -d '[:space:]' < coverage-baseline)
actual=$(cargo llvm-cov report --ignore-filename-regex '/tests/' --json --summary-only | jq -r '.data[0].totals.lines.percent')
rounded=$(awk -v a="$actual" 'BEGIN { printf "%.1f", a }')

echo "line coverage ${actual}% (baseline ${baseline}%)"

if awk -v a="$actual" -v b="$baseline" 'BEGIN { exit !(a < b - 0.05) }'; then
  echo "coverage fell below the baseline of ${baseline}%"
  exit 1
fi

if awk -v a="$actual" -v b="$baseline" 'BEGIN { exit !(a >= b + 0.15) }'; then
  echo "coverage rose: write ${rounded} to coverage-baseline"
  exit 1
fi
