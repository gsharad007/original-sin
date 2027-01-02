#!/usr/bin/env bash
# usage: scripts/release-gate.sh <commit> [ref] (fails unless a nightly or hand-started run of ci.yml passed on that commit, starting one on ref when given; needs GH_TOKEN with actions: write to start one, else read)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
commit=$(git rev-parse --verify "${1:?usage: scripts/release-gate.sh <commit> [ref]}^{commit}")
ref=${2:-}
green=$(gh api "repos/{owner}/{repo}/actions/workflows/ci.yml/runs?status=success&per_page=100&head_sha=$commit" \
  --jq '[.workflow_runs[] | select(.event == "schedule" or .event == "workflow_dispatch") | .html_url][0] // ""')
if [ -z "$green" ]; then
  if [ -z "$ref" ]; then
    echo "no green nightly on $commit: start one with gh workflow run ci.yml --ref <tag or branch at that commit>, then run the release again once it passes"
  else
    gh workflow run ci.yml --ref "$ref"
    echo "no green nightly on $commit: started one on $ref; once it passes, re-run the failed jobs of this release"
  fi
  exit 1
fi
echo "green nightly: $green"
