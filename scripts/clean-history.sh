#!/usr/bin/env bash
# usage: scripts/clean-history.sh <branch> <name> <email> [base-ref]
set -euo pipefail
branch=${1:?branch} name=${2:?name} email=${3:?email} base=${4:-origin/main}
export FILTER_BRANCH_SQUELCH_WARNING=1 NEW_NAME=$name NEW_EMAIL=$email
if ! git diff --quiet || ! git diff --cached --quiet; then echo "working tree not clean"; exit 1; fi
old=$(git rev-parse "$branch")
git branch -f "$branch-clean" "$branch"
git filter-branch -f \
  --env-filter '
case "$GIT_AUTHOR_EMAIL" in *anthropic.com) GIT_AUTHOR_NAME=$NEW_NAME; GIT_AUTHOR_EMAIL=$NEW_EMAIL;; esac
case "$GIT_COMMITTER_EMAIL" in *anthropic.com) GIT_COMMITTER_NAME=$NEW_NAME; GIT_COMMITTER_EMAIL=$NEW_EMAIL;; esac' \
  --msg-filter 'head -n1' \
  "$base..$branch-clean"
[ "$(git rev-parse "$old^{tree}")" = "$(git rev-parse "$branch-clean^{tree}")" ] || { echo "tree changed"; exit 1; }
git checkout -q "$branch-clean"
scripts/check-hygiene.sh "$base"
echo "ok: $branch-clean ($old -> $(git rev-parse "$branch-clean"))"
