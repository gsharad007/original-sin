#!/usr/bin/env bash
# usage: scripts/installer.sh <version> (on Windows builds the Inno Setup installer of the release build into dist, installing Inno Setup 6 first if it is missing)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
version=${1:?version}
programs=$(printenv 'ProgramFiles(x86)' || echo 'C:/Program Files (x86)')
iscc="$programs/Inno Setup 6/ISCC.exe"
[ -x "$iscc" ] || choco install innosetup --yes --no-progress
"$iscc" "/DAppVersion=$version" "/O$PWD/dist" packaging/windows/original-sin.iss
