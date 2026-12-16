#!/usr/bin/env bash
# usage: scripts/release.sh X.Y.Z (dates the changelog's Unreleased section, sets the workspace version, commits and tags)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
version="${1:?usage: scripts/release.sh X.Y.Z}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "not X.Y.Z: $version"; exit 1; }
[ -z "$(git status --porcelain)" ] || { echo "working tree not clean"; exit 1; }
[ -f Cargo.toml ] || { echo "no Cargo.toml to take the version"; exit 1; }
scripts/changelog.py release "$version"
sed -i "0,/^version = \".*\"/s//version = \"$version\"/" Cargo.toml
cargo update --workspace
git commit -qam "Releasing $version"
git tag "v$version"
echo "tagged v$version; run: git push --follow-tags"
