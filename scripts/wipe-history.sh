#!/usr/bin/env bash
# usage: SIGN=0 BUNDLE=<path> scripts/wipe-history.sh <name> <email> [--push]
set -euo pipefail
name=${1:?name} email=${2:?email} push=${3:-}
cd "$(git rev-parse --show-toplevel)"
export FILTER_BRANCH_SQUELCH_WARNING=1 NEW_NAME=$name NEW_EMAIL=$email
sign=-S; [ "${SIGN:-1}" = 0 ] && sign=
export SIGN_FLAG=$sign
bundle=${BUNDLE:-$(cd .. && pwd)/$(basename "$PWD")-before-wipe.bundle}
if ! git diff --quiet || ! git diff --cached --quiet; then echo "working tree not clean"; exit 1; fi
git fetch -q --prune origin

for r in $(git for-each-ref --format='%(refname)' refs/remotes/origin | grep -v '/HEAD$' | sed 's|^refs/remotes/origin/||'); do
  git show-ref -q --verify "refs/heads/$r" || git branch -q "$r" "origin/$r"
done
for b in $(git for-each-ref --format='%(refname:short)' refs/heads); do
  git show-ref -q --verify "refs/remotes/origin/$b" || { echo "dropping local-only branch $b"; git branch -D -q "$b"; }
done
git for-each-ref --format='%(refname)' refs/original | xargs -r -n1 git update-ref -d

git bundle create "$bundle" --all >/dev/null 2>&1
git bundle verify "$bundle" >/dev/null 2>&1 || { echo "bundle not valid"; exit 1; }
echo "rollback bundle: $bundle"

trees=$(mktemp)
for b in $(git for-each-ref --format='%(refname:short)' refs/heads); do echo "$b $(git rev-parse "$b^{tree}")"; done > "$trees"

git filter-branch -f \
  --env-filter 'GIT_AUTHOR_NAME=$NEW_NAME; GIT_AUTHOR_EMAIL=$NEW_EMAIL; GIT_COMMITTER_NAME=$NEW_NAME; GIT_COMMITTER_EMAIL=$NEW_EMAIL' \
  --commit-filter 'head -n1 | awk "{ if (length(\$0) > 120) { s = substr(\$0, 1, 120); sub(/ [^ ]*\$/, \"\", s); print s } else print }" | git commit-tree $SIGN_FLAG "$@"' \
  --tag-name-filter cat \
  -- --branches --tags >/dev/null

fail=0
while read -r b t; do
  [ "$(git rev-parse "$b^{tree}")" = "$t" ] || { echo "TREE CHANGED: $b"; fail=1; }
done < "$trees"
rm -f "$trees"
n=$(git log --branches --tags --format='%an <%ae>|%cn <%ce>' | sort -u | wc -l)
[ "$n" -eq 1 ] || { echo "more than one identity left"; fail=1; }
if git log --branches --tags --format='%an <%ae>%n%cn <%ce>%n%B' | grep -iE 'claude|anthropic|co-authored-by|generated with|assisted-by|session_[0-9a-z]+|\bLLM\b|\bAI\b'; then echo "trace left in commits"; fail=1; fi
for c in $(git rev-list --branches --tags --no-merges); do
  if [ "$(git log -1 --format=%B "$c" | sed '/^$/d' | wc -l)" -gt 1 ] || [ "$(git log -1 --format=%s "$c" | wc -c)" -gt 121 ]; then
    echo "long message: $c"; fail=1
  fi
done
if [ -z "$sign" ]; then
  echo "unsigned (SIGN=0)"
elif git log --branches --tags --format='%G?' | grep -v '^G$' >/dev/null; then
  echo "unsigned commits left"; fail=1
fi
[ $fail -eq 0 ] || { echo "verification failed; local only, nothing pushed. Roll back with the bundle."; exit 1; }

git for-each-ref --format='%(refname)' refs/original | xargs -r -n1 git update-ref -d
git reflog expire --expire=now --all
git gc -q --prune=now
echo "ok: history rewritten, verified, local only"
if [ "$push" = --push ]; then
  git push --force origin --all
  git push --force origin --tags
  echo "pushed. GitHub keeps old commits under refs/pull/*: close or delete those PRs"
else
  echo "to publish: git push --force origin --all && git push --force origin --tags"
fi
