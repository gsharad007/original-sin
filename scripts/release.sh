#!/usr/bin/env bash
# usage: scripts/release.sh X.Y.Z (on a branch: dates the changelog's Unreleased section, sets the workspace version and commits as the repo owner)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
version="${1:?usage: scripts/release.sh X.Y.Z}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "not X.Y.Z: $version"; exit 1; }
[ -z "$(git status --porcelain)" ] || { echo "working tree not clean"; exit 1; }
! git rev-parse --verify --quiet "refs/tags/v$version" > /dev/null || { echo "v$version exists: pick the next version"; exit 1; }
scripts/workspace.py version > /dev/null
scripts/changelog.py release "$version"
scripts/workspace.py version "$version"
cargo update --workspace
as_owner commit -qam "Releasing $version"
echo "committed; once it is merged into main, run: scripts/release-tag.sh $version"
