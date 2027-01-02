#!/usr/bin/env bash
# usage: scripts/nightly-due.sh (writes due=no for a scheduled run whose commit already passed one, except on Mondays, which catches new advisories and tools; due=yes otherwise; reads EVENT, WEEKDAY and GH_TOKEN)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
due=yes
if [ "${EVENT:-}" = schedule ] && [ "${WEEKDAY:-$(date -u +%u)}" != 1 ]; then
  green=$(gh api 'repos/{owner}/{repo}/actions/workflows/ci.yml/runs?event=schedule&status=success&per_page=1' --jq '.workflow_runs[0].head_sha // ""')
  [ "$green" != "$(git rev-parse HEAD)" ] || due=no
fi
echo "due=$due" | tee -a "${GITHUB_OUTPUT:-/dev/null}"
