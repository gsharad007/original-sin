#!/usr/bin/env bash
# usage: scripts/last-passed.sh fallback (in CI, sets SINCE for later steps to the newest commit of this branch whose push passed in full, so that a check of what changed since leaves out no push whose run failed or was cancelled; to the fallback where there is none)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
since=$1
passed=$(gh api -X GET 'repos/{owner}/{repo}/actions/workflows/ci.yml/runs' -f branch="$GITHUB_REF_NAME" -f event=push -f status=success -f per_page=50 --jq '.workflow_runs[].head_sha')
for commit in $passed; do
  # WHY: after a forced push the commit may not be in the history any more
  if git merge-base --is-ancestor "$commit" HEAD 2> /dev/null; then since=$commit; break; fi
done
echo "SINCE=$since" | tee -a "${GITHUB_ENV:-/dev/null}"
