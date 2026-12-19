#!/usr/bin/env bash
# usage: scripts/check/scorecard.sh [results.json] (fails when an OpenSSF Scorecard check listed in quality/scorecard.txt scores below its minimum)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
results=${1:-results.json}
[ -f "$results" ] || { echo "skip: no $results; the deep CI job runs Scorecard first"; exit 0; }
need jq
jq -r '.checks[] | select(.score < 10) | "\(.score)\t\(.name)\t\(.reason)"' "$results"
bad=0
while read -r check least; do
  [ -n "$check" ] || continue
  score=$(jq -r --arg c "$check" '[.checks[] | select(.name == $c) | .score][0] // "missing"' "$results")
  if [ "$score" = missing ] || [ "$score" -lt "$least" ]; then
    echo "$check scored $score, below $least:"
    jq -r --arg c "$check" '.checks[] | select(.name == $c) | .details[]?' "$results"
    bad=1
  fi
done < quality/scorecard.txt
[ "$bad" -eq 0 ] && echo "Scorecard $(jq -r .score "$results"); every check in quality/scorecard.txt at its minimum"
exit $bad
