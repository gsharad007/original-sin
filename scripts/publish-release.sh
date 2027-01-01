#!/usr/bin/env bash
# usage: scripts/publish-release.sh <tag> <commit> [dir] (publishes the packages in dir, default dist, with SHA256SUMS)
set -euo pipefail
tag=${1:?tag} commit=${2:?commit} dir=${3:-dist}
cd "$(git rev-parse --show-toplevel)"
notes=$(scripts/changelog.py notes "${tag#v}")
notes+=$'\n\n'$(< packaging/downloads.md)
cd "$dir"
cat ./*.sha256 > SHA256SUMS
rm ./*.sha256
shopt -s nullglob
packages=(./*.tar.gz ./*.zip ./*.deb ./*-setup.exe ./*.nupkg ./releases.*.json)
[ ${#packages[@]} -gt 0 ] || { echo "no packages in $dir to publish"; exit 1; }
gh release create "$tag" "${packages[@]}" SHA256SUMS --target "$commit" --title "$tag" --notes "$notes"
