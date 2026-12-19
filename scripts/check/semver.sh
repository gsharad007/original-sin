#!/usr/bin/env bash
# usage: scripts/check/semver.sh (fails on a breaking API change since the last v* tag in a crate that is published)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
[ -f Cargo.toml ] || { echo "skip: no Cargo.toml"; exit 0; }
mapfile -t published < <(scripts/workspace.py crates | awk -F'\t' '$3 == "yes" { print $1 }')
[ ${#published[@]} -gt 0 ] || { echo "skip: no crate is published (publish = false)"; exit 0; }
tag=$(git describe --tags --abbrev=0 --match 'v[0-9]*' 2> /dev/null) || [ $? -eq 128 ]
[ -n "$tag" ] || { echo "skip: no release tag yet"; exit 0; }
need cargo-semver-checks
for crate in "${published[@]}"; do
  cargo semver-checks check-release -p "$crate" --baseline-rev "$tag"
done
