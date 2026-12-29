#!/usr/bin/env bash
# usage: scripts/package.sh <label> <os> [exe-suffix]
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
label=${1:?label} os=${2:?os} exe=${3:-}
name="$(basename "$PWD")-$label-$os-$(uname -m)"
if [[ $label == v* ]]; then
  version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
  [ "v$version" = "$label" ] || { echo "tag $label, but Cargo.toml says $version"; exit 1; }
fi
mapfile -t bins < <(cargo metadata --no-deps --format-version 1 |
  grep -oE '"kind":\["bin"\],"crate_types":\["bin"\],"name":"[^"]+"' | sed 's/.*"name":"//; s/"$//' | sort -u)
[ ${#bins[@]} -gt 0 ] || { echo "the workspace has no binaries to package"; exit 1; }
rm -rf "dist/$name"
mkdir -p "dist/$name"
for bin in "${bins[@]}"; do cp "target/release/$bin$exe" "dist/$name/"; done
for doc in README.md LICENSE*; do [ -f "$doc" ] && cp "$doc" "dist/$name/"; done
if [ "$os" = linux ]; then cp packaging/linux/*.desktop packaging/icon/*-256.png "dist/$name/"; fi
cargo cyclonedx --format json --all-features --no-build-deps --spec-version 1.5 -q
mkdir -p "dist/$name/sbom"
while IFS= read -r -d '' sbom; do mv "$sbom" "dist/$name/sbom/"; done < <(find . -name '*.cdx.json' -not -path './target/*' -not -path './dist/*' -print0)
if [ "$os" = windows ]; then (cd dist && 7z a -bso0 "$name.zip" "$name"); else tar -czf "dist/$name.tar.gz" -C dist "$name"; fi
(cd dist && sha256sum "$name".* > "$name.sha256")
if [ "$os" = linux ]; then
  need cargo-deb
  cargo deb -p original-sin --no-build --locked --output dist
  (cd dist && sha256sum ./*.deb | sed 's| \./| |' >> "$name.sha256")
fi
if [ "$os" = windows ]; then
  version=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
  scripts/installer.sh "$version"
  scripts/velopack.sh "$version" "target/release/original-sin$exe"
  cp dist/velopack/OriginalSin-win-Setup.exe "dist/original-sin-$version-windows-x86_64-self-updating-setup.exe"
  cp "dist/velopack/OriginalSin-$version-full.nupkg" dist/velopack/releases.win.json dist/
  (cd dist && sha256sum ./*-setup.exe ./*.nupkg ./releases.win.json | sed 's| \./| |' >> "$name.sha256")
fi
echo "dist/$name"
