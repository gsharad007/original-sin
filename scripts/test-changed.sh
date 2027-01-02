#!/usr/bin/env bash
# usage: scripts/test-changed.sh [base] (clippy and the unit tests of each crate with a file changed since base, default the default branch; CI tests the crates that depend on them)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
[ -f Cargo.toml ] || { echo "skip: no Cargo.toml"; exit 0; }
need cargo-nextest
base=${1:-$(default_base)}
if ! git rev-parse --verify --quiet "$base^{commit}" > /dev/null || ! fork=$(git merge-base "$base" HEAD); then
  echo "skip: no history shared with $base; CI tests the pull request"
  exit 0
fi
changed=$(git diff --name-only --no-renames "$fork" && git ls-files --others --exclude-standard)
libs=$(scripts/workspace.py libs)
members=$(scripts/workspace.py crates)
picked=() kinds=(--bins)
while IFS=$'\t' read -r name dir _; do
  prefix=$dir/
  [ "$dir" != . ] || prefix=""
  awk -v p="$prefix" 'index($0, p) == 1 { found = 1 } END { exit !found }' <<< "$changed" || continue
  picked+=(-p "$name")
  ! grep -qxF "$name" <<< "$libs" || kinds=(--bins --lib)
done <<< "$members"
[ ${#picked[@]} -gt 0 ] || { echo "skip: no crate changed since $base"; exit 0; }
cargo clippy "${picked[@]}" --all-targets --all-features --locked -- -D warnings
cargo nextest run "${picked[@]}" --all-features --locked "${kinds[@]}" --no-tests=pass
