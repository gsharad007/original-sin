#!/usr/bin/env bash
# usage: scripts/test-installers.sh (on a Windows machine that is thrown away afterwards: installs the app with each installer in dist, sees that Windows offers it for photos, updates the one that can, and uninstalls it again)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
[ -n "${CI:-}" ] || { echo "this installs and uninstalls the app for the user: run it in CI"; exit 1; }
# WHY: Git Bash turns an argument that opens with a slash into a path, and these are options
export MSYS2_ARG_CONV_EXCL='*'
kind='HKCU\Software\Classes\OriginalSin.Photo\shell\open\command'
offers='HKCU\Software\Classes\.jpg\OpenWithProgids'
settled() {
  local tries
  for tries in $(seq 60); do
    if "$@"; then return 0; fi
    sleep 1
  done
  echo "after $tries seconds still not so: $*"
  return 1
}
is_offered() {
  reg query "$offers" /v OriginalSin.Photo > /dev/null 2>&1 && reg query "$kind" /ve | grep -F "$1" > /dev/null
}
is_gone() {
  [ ! -e "$1" ] && ! reg query "$offers" /v OriginalSin.Photo > /dev/null 2>&1 && ! reg query "$kind" > /dev/null 2>&1
}
local_data=$(cygpath "$LOCALAPPDATA")

echo "Inno Setup: install, then uninstall"
app="$local_data/Programs/Original Sin"
setup=$(find dist -maxdepth 1 -name "original-sin-*-setup.exe")
"$setup" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CURRENTUSER
settled test -f "$app/original-sin.exe"
settled is_offered 'Programs\Original Sin\original-sin.exe'
"$app/unins000.exe" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART
settled is_gone "$app/original-sin.exe"

echo "Velopack: install, update, then uninstall"
app="$local_data/OriginalSin"
dist/velopack/OriginalSin-win-Setup.exe --silent
settled test -f "$app/current/original-sin.exe"
settled is_offered 'OriginalSin\current\original-sin.exe'
scripts/velopack.sh 999.0.0 target/release/original-sin.exe
cp dist/velopack/OriginalSin-999.0.0-full.nupkg "$app/packages/"
running=$(powershell -NoProfile -Command '(Start-Process ping "-n 5 127.0.0.1" -WindowStyle Hidden -PassThru).Id' | tr -d '\r')
"$app/Update.exe" apply --silent --norestart --waitPid "$running" --package "$(cygpath -w "$app/packages/OriginalSin-999.0.0-full.nupkg")"
settled grep -F '<version>999.0.0</version>' "$app/current/sq.version"
settled is_offered 'OriginalSin\current\original-sin.exe'
"$app/Update.exe" --uninstall --silent
settled is_gone "$app/current/original-sin.exe"
