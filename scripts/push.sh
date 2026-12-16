#!/usr/bin/env bash
# usage: scripts/push.sh [base-ref]
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
base=${1:-origin/main}
branch=$(git rev-parse --abbrev-ref HEAD)
mkdir -p target
scripts/verify.sh full "$base" 2>&1 | tee target/push.log
scripts/check-hygiene.sh "$base"
for wait in 2 4 8 16; do
  git push -u origin "$branch" && exit 0
  sleep "$wait"
done
exit 1
