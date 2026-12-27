#!/usr/bin/env bash
# usage: scripts/velopack.sh <version> <program.exe> (packs the program with Velopack into dist/velopack: an installer, and the package and list that installed copies update from; needs .NET, and sends nothing)
set -euo pipefail
version=${1:?version} program=$(realpath "${2:?program.exe}")
cd "$(git rev-parse --show-toplevel)"
export DOTNET_CLI_TELEMETRY_OPTOUT=1 DOTNET_NOLOGO=1 DOTNET_ROLL_FORWARD=Major
vpk_version=1.2.161
tool=.tools/vpk-$vpk_version
[ -d "$tool" ] || dotnet tool install vpk --version "$vpk_version" --tool-path "$tool"
folder=dist/velopack-files
rm -rf "$folder"
mkdir -p "$folder"
cp "$program" "$folder/original-sin.exe"
cp README.md "$folder/"
cp LICENSE "$folder/LICENSE.txt"
"$tool/vpk" "[win]" pack --packId OriginalSin --packVersion "$version" --packDir "$folder" --mainExe original-sin.exe \
  --packTitle "Original Sin" --packAuthors gsharad007 --icon packaging/icon/original-sin.ico \
  --runtime win-x64 --shortcuts StartMenuRoot --channel win --delta None --outputDir dist/velopack
rm -rf "$folder"
