#!/usr/bin/env bash
# usage: scripts/ratchet-where.sh [base, default HEAD]
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
base=${1:-HEAD}
tree=target/ratchet-where/tree
rm -rf "$tree"; git worktree prune
git worktree add -q --detach "$tree" "$base"
trap 'git worktree remove --force "$tree"' EXIT
cp scripts/check/ratchet.sh "$tree/scripts/check/ratchet.sh"
(cd "$tree" && CARGO_TARGET_DIR="$PWD/../../ratchet-old" scripts/check/ratchet.sh --list) > target/ratchet-where/before
scripts/check/ratchet.sh --list > target/ratchet-where/after
awk -F': warning: ' '
  { split($1, at, ":"); key = at[1] " " substr($2, 1, 24) }
  FNR == NR { was[key]++; next }
  { now[key]++; lines[key] = lines[key] $0 "\n" }
  END { for (k in now) if (now[k] > was[k] + 0) printf "%s", lines[k] }
' target/ratchet-where/before target/ratchet-where/after | sort
