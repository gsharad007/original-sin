#!/usr/bin/env bash
# usage: scripts/check/patterns.sh (fails on a ban or need rule of quality/patterns.txt: forbidden APIs, required build settings)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
bad=0
while IFS=$'\t' read -r kind spec regex message; do
  [ -n "$kind" ] || continue
  read -ra specs <<< "$spec"
  case $kind in
    ban)
      status=0
      found=$(git grep --untracked -nIP -e "$regex" -- "${specs[@]}" ':!vendor') || status=$?
      case $status in
        0) echo "$found"; echo "$message"; bad=1 ;;
        1) ;;
        *) echo "quality/patterns.txt: rule '$regex' does not run"; bad=1 ;;
      esac ;;
    need)
      while IFS= read -r f; do
        grep -qP -e "$regex" "$f" || { echo "$f: $message"; bad=1; }
      done < <(tracked "${specs[@]}" ':!vendor') ;;
    *) echo "quality/patterns.txt: unknown kind '$kind': use ban or need"; bad=1 ;;
  esac
done < quality/patterns.txt
exit $bad
