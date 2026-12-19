#!/usr/bin/env bash
# usage: scripts/commit.sh "message" [path...] | --amend (stages the paths, or everything, checks, then commits as the repo owner)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
[ $# -ge 1 ] || { echo 'usage: scripts/commit.sh "message" [path...] | --amend'; exit 2; }
message=$1 amend=no
shift
paths=("$@")
if [ "$message" = --amend ]; then amend=yes message=$(git log -1 --format=%s); fi
printf '%s\n' "$message" | scripts/message.sh subject || exit 2
if [ "$amend" = yes ]; then git reset -q --soft HEAD~1; fi
if [ -f Cargo.toml ]; then
  cargo fmt --all
  mapfile -t files < <(git ls-files --cached --others --exclude-standard '*.rs' ':!vendor')
  scripts/short-else.py --fix "${files[@]}"
  scripts/check/ratchet.sh --lower
fi
if [ ${#paths[@]} -gt 0 ]; then git add -A -- "${paths[@]}"; else git add -A; fi
scripts/verify.sh fast
scripts/check/clippy.sh
ref=origin/main
git rev-parse --verify --quiet "$ref^{commit}" > /dev/null || ref=HEAD
git rev-parse --verify --quiet "$ref^{commit}" > /dev/null || { echo "no commit to take the owner from: make the first commit by hand"; exit 2; }
owner=$(git log -1 --format='%an%x09%ae' "$ref")
git -c user.name="${owner%%$'\t'*}" -c user.email="${owner#*$'\t'}" commit -q -m "$message"
git log --oneline -1
