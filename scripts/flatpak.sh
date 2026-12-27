#!/usr/bin/env bash
# usage: scripts/flatpak.sh <tag> (writes what Flathub builds this released tag from into dist/flathub; it sends nothing)
set -euo pipefail
tag=${1:?tag}
cd "$(git rev-parse --show-toplevel)"
commit=$(git rev-parse --verify "$tag^{commit}")
folder=dist/flathub
rm -rf "$folder"
mkdir -p "$folder"
id=io.github.gsharad007.original-sin
sed -e "s/@TAG@/$tag/" -e "s/@COMMIT@/$commit/" "packaging/flatpak/$id.yaml" > "$folder/$id.yaml"
cp packaging/flatpak/flathub.json "$folder/"
scripts/cargo-sources.py > "$folder/cargo-sources.json"
echo "$folder"
