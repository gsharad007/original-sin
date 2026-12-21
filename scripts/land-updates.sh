#!/usr/bin/env bash
# usage: PATCH=<base64 gzip patch> scripts/land-updates.sh <base> <tree> "<pr-number...>" (commits take-update.sh's updates as the owner and pushes them)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
if [ $# -ne 3 ] || [ -z "${PATCH:-}" ]; then
  echo 'usage: PATCH=<base64 gzip patch> scripts/land-updates.sh <base> <tree> "<pr-number...>"'; exit 2
fi
base=$1 tree=$2
read -ra taken <<< "$3"
branch=$(gh api 'repos/{owner}/{repo}' --jq .default_branch)
name=$(git log -1 --format=%an "$base")
email=$(git log -1 --format=%ae "$base")
git checkout -q --detach "$base"
base64 -d <<< "$PATCH" | gunzip | git -c user.name="$name" -c user.email="$email" am -q --committer-date-is-author-date
[ "$(git rev-parse 'HEAD^{tree}')" = "$tree" ] || { echo "the patch does not give the tree the checks passed"; exit 1; }
bad=0
for c in $(git rev-list "$base..HEAD"); do
  for who in "$(git log -1 --format='%an <%ae>' "$c")" "$(git log -1 --format='%cn <%ce>' "$c")"; do
    [ "$who" = "$name <$email>" ] || { echo "commit $c: $who is not the owner"; bad=1; }
  done
  git log -1 --format=%B "$c" | scripts/message.sh subject || { echo "commit $c: its message breaks the commit rule"; bad=1; }
  git diff-tree --no-commit-id --name-only -r "$c" | scripts/dependabot.py paths || bad=1
done
[ $bad -eq 0 ] || exit 1
auth=$(printf 'x-access-token:%s' "$GH_TOKEN" | base64 -w0)
GIT_CONFIG_COUNT=1 GIT_CONFIG_KEY_0=http.https://github.com/.extraheader GIT_CONFIG_VALUE_0="AUTHORIZATION: basic $auth" \
  git push -q origin "HEAD:refs/heads/$branch"
for n in "${taken[@]}"; do
  [[ $n =~ ^[0-9]+$ ]] || { echo "$n is not a pull request number"; exit 1; }
  [ "$(gh api "repos/{owner}/{repo}/pulls/$n" --jq '.user.login')" = "dependabot[bot]" ] || { echo "#$n is not by Dependabot: left open"; continue; }
  gh api -X PATCH "repos/{owner}/{repo}/pulls/$n" -f state=closed --silent
done
gh api -X POST 'repos/{owner}/{repo}/actions/workflows/ci.yml/dispatches' -f ref="$branch"
echo "landed $(git rev-list --count "$base..HEAD") update commits on $branch and started CI"
