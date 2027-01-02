#!/usr/bin/env bash
# usage: scripts/check/wiring.sh (fails on a check missing from verify.sh or every workflow, or without its usage line)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
bad=0
for script in scripts/check/*.sh; do
  name=$(basename "$script" .sh)
  [ "$name" = commits ] || grep -qE "^(fast|full|deep)=.*\b$name\b" scripts/verify.sh || { echo "$name: not in a group of scripts/verify.sh"; bad=1; }
  grep -qF "scripts/check/$name.sh" .github/workflows/*.yml || { echo "$name: not run by a workflow in .github/workflows"; bad=1; }
  head -2 "$script" | grep '^# .*usage: scripts/check/' >/dev/null || { echo "$script: second line must say what it fails on and its usage"; bad=1; }
done
exit $bad
