#!/usr/bin/env bash
# usage: RUN_URL=<url> scripts/nightly-failed.sh (opens the issue "Nightly run failed", or comments on it while it is open; needs GH_TOKEN with issues: write)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
title="Nightly run failed"
body="Failed: ${RUN_URL:?usage: RUN_URL=<url> scripts/nightly-failed.sh}"
open=$(gh api 'repos/{owner}/{repo}/issues?state=open&per_page=100' --jq "[.[] | select(.title == \"$title\") | .number][0] // \"\"")
if [ -n "$open" ]; then
  gh api -X POST "repos/{owner}/{repo}/issues/$open/comments" -f "body=$body" --silent
else
  gh api -X POST 'repos/{owner}/{repo}/issues' -f "title=$title" -f "body=$body" --silent
fi
