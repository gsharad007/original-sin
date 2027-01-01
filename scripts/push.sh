#!/usr/bin/env bash
# usage: scripts/push.sh [base-ref]
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
base=${1:-$(default_base)}
branch=$(git rev-parse --abbrev-ref HEAD)
mkdir -p target
scripts/test-changed.sh "$base" 2>&1 | tee target/push.log
scripts/check-hygiene.sh "$base"
for wait in 2 4 8 16; do
  CHECKED=$(git rev-parse HEAD) git push -u origin "$branch" && exit 0
  sleep "$wait"
done
exit 1
