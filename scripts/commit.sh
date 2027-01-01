#!/usr/bin/env bash
# usage: scripts/commit.sh "message" [path...] | --amend (stages the paths, or every change git tracks, refusing a new file nobody added; runs the commit checks once, here or in the hook, then commits as the repo owner)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
[ $# -ge 1 ] || { echo 'usage: scripts/commit.sh "message" [path...] | --amend'; exit 2; }
message=$1 amend=no
shift
paths=("$@")
if [ "$message" = --amend ]; then amend=yes message=$(git log -1 --format=%s); fi
printf '%s\n' "$message" | scripts/message.sh subject || exit 2
if [ ${#paths[@]} -eq 0 ]; then
  mapfile -d '' strays < <(git ls-files -z --others --exclude-standard)
  if [ ${#strays[@]} -gt 0 ]; then
    printf '%s: not added\n' "${strays[@]}"
    echo "git add each file above that belongs in this commit, or name it, or ignore it"
    exit 1
  fi
fi
if [ -f Cargo.toml ]; then
  cargo fmt --all
  mapfile -t files < <(git ls-files --cached --others --exclude-standard '*.rs' ':!vendor')
  scripts/short-else.py --fix "${files[@]}"
  scripts/check/ratchet.sh --lower
fi
if [ ${#paths[@]} -gt 0 ]; then git add -A -- "${paths[@]}"; else git add -A; fi
[ "$(git config --default '' --get core.hooksPath)" = .githooks ] || scripts/verify.sh commit
if [ "$amend" = yes ]; then git reset -q --soft HEAD~1; fi
as_owner commit -q -m "$message"
git log --oneline -1
