#!/usr/bin/env bash
# usage: scripts/reword-history.sh <branch> <map> [base-ref] (copies the branch to <branch>-reworded with each subject in the tab-separated map replaced; no push)
set -euo pipefail
if [ "${1:-}" = --subject ]; then
  subject=$(head -n1)
  awk -F '\t' -v s="$subject" '$1 == s { print $2; found = 1 } END { if (!found) print s }' "$2"
  exit 0
fi
here=$(dirname "$(realpath "$0")")
cd "$(git rev-parse --show-toplevel)"
[ $# -ge 2 ] || { echo "usage: scripts/reword-history.sh <branch> <map> [base-ref]"; exit 2; }
branch=$1 base=${3:-}
[ -z "$(git status --porcelain --untracked-files=no)" ] || { echo "the working tree has changes: commit or stash them first"; exit 1; }
export FILTER_BRANCH_SQUELCH_WARNING=1 REWORD_SELF REWORD_MAP
REWORD_SELF=$here/reword-history.sh
REWORD_MAP=$(realpath "$2")
git branch -f "$branch-reworded" "$branch"
range=("$branch-reworded")
[ -z "$base" ] || range=("$base..$branch-reworded")
git filter-branch -f --msg-filter '"$REWORD_SELF" --subject "$REWORD_MAP"' -- "${range[@]}" > /dev/null 2>&1
[ "$(git rev-parse "$branch^{tree}")" = "$(git rev-parse "$branch-reworded^{tree}")" ] || { echo "the file tree changed"; exit 1; }
bad=0
for c in $(git rev-list "${range[@]}"); do
  if ! git log -1 --format=%B "$c" | "$here/message.sh" subject > /dev/null; then
    echo "commit $c: '$(git log -1 --format=%s "$c")' still breaks the commit rule: add it to the map"; bad=1
  fi
done
[ $bad -eq 0 ] || exit 1
echo "ok: $branch-reworded ($(git rev-parse "$branch") -> $(git rev-parse "$branch-reworded")); publish with scripts/publish-history.sh"
