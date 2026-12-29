#!/usr/bin/env bash
# usage: scripts/winget.sh <version> <setup.exe> (writes the files that offer this released installer through winget into dist/winget, laid out as microsoft/winget-pkgs is; it sends nothing)
set -euo pipefail
version=${1:?version} setup=$(realpath "${2:?setup.exe}")
cd "$(git rev-parse --show-toplevel)"
sum=$(sha256sum "$setup" | cut -c1-64 | tr '[:lower:]' '[:upper:]')
folder="dist/winget/manifests/g/gsharad007/OriginalSin/$version"
mkdir -p "$folder"
for template in packaging/winget/*.yaml; do
  sed -e "s/@VERSION@/$version/g" -e "s/@SHA256@/$sum/g" "$template" > "$folder/$(basename "$template")"
done
echo "$folder"
