#!/usr/bin/env bash
# usage: scripts/check/markers.sh (fails on trailing whitespace and on binary files not listed in quality/binaries.txt)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
bad=0
if git grep -nIE '[[:blank:]]+$' -- . ':!vendor'; then
  echo "trailing whitespace above: remove it"; bad=1
fi
listed=()
if [ -f quality/binaries.txt ]; then mapfile -t listed < <(awk '!/^#/ { print $1 }' quality/binaries.txt); fi
while read -r info path; do
  [ "$info" = i/-text ] || continue
  if ! printf '%s\n' "${listed[@]}" | grep -qxF "$path"; then
    echo "$path: binary file; list it in quality/binaries.txt as '<path> <reason>', images stripped of metadata"; bad=1
  fi
done < <(git ls-files --eol | awk '{ print $1, $NF }')
exit $bad
