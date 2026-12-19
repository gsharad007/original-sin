#!/usr/bin/env bash
# usage: scripts/publish-history.sh <branch> <expected-remote-sha> <candidate-ref> [--publish] [remote]
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
branch=${1:?branch} expected=${2:?expected remote sha} candidate=${3:?candidate ref} publish=${4:-} remote=${5:-origin}
[[ $expected =~ ^([0-9a-f]{40}|[0-9a-f]{64})$ ]] || { echo "expected must be a full commit id"; exit 2; }
target=refs/heads/$branch
git check-ref-format "$target"
old=$(git rev-parse --verify --end-of-options "$expected^{commit}")
new=$(git rev-parse --verify --end-of-options "$candidate^{commit}")
if [ "$old" = "$new" ] || [ "$(git rev-parse "$old^{tree}")" != "$(git rev-parse "$new^{tree}")" ]; then
  echo "expected a different commit with an identical tree"; exit 1
fi
tip=$(git ls-remote --exit-code --refs -- "$remote" "$target")
[ "$tip" = "$expected"$'\t'"$target" ] || { echo "remote tip changed: inspect the branch again before publishing"; exit 1; }
echo "$remote/$branch: $old -> $new (identical file tree)"
[ "$publish" = --publish ] || exit 0
backup=refs/heads/backup/history-$old
current=""
if git show-ref --verify --quiet "$backup"; then current=$(git show-ref --verify --hash "$backup"); fi
absent=$(git hash-object --stdin < /dev/null | tr '0-9a-f' '0')
[ "$current" = "$old" ] || git update-ref "$backup" "$old" "$absent"
git push "--force-with-lease=$target:$expected" -- "$remote" "$new:$target"
published=$(git ls-remote --exit-code --refs -- "$remote" "$target")
[ "$published" = "$new"$'\t'"$target" ] || { echo "the remote no longer matches the published candidate"; exit 1; }
echo "published $new; the old tip is kept at $backup"
