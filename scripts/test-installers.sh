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
menu="$(cygpath "$APPDATA")/Microsoft/Windows/Start Menu/Programs"
classic="$local_data/Programs/Original Sin" updating="$local_data/OriginalSin"
classic_opens='Programs\Original Sin\original-sin.exe' updating_opens='OriginalSin\current\original-sin.exe'
classic_setup=$(find dist -maxdepth 1 -name "original-sin-*-setup.exe" -not -name "*self-updating*")
updating_setup=$(find dist -maxdepth 1 -name "*-self-updating-setup.exe")
install_classic() {
  "$classic_setup" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART /CURRENTUSER
  settled test -f "$classic/original-sin.exe"
  settled test -f "$menu/Original Sin.lnk"
  settled is_offered "$classic_opens"
}
install_updating() {
  "$updating_setup" --silent
  settled test -f "$updating/current/original-sin.exe"
  settled test -f "$menu/gsharad007/Original Sin.lnk"
}
uninstall_classic() {
  "$classic/unins000.exe" /VERYSILENT /SUPPRESSMSGBOXES /NORESTART
  settled test ! -e "$classic/original-sin.exe"
}
uninstall_updating() {
  "$updating/Update.exe" --uninstall --silent
  settled test ! -e "$updating/current/original-sin.exe"
}

echo "the classic installer alone"
install_classic
uninstall_classic
settled is_gone "$classic/original-sin.exe"

echo "the self-updating one alone, with an update"
install_updating
settled is_offered "$updating_opens"
scripts/velopack.sh 999.0.0 target/release/original-sin.exe
cp dist/velopack/OriginalSin-999.0.0-full.nupkg "$updating/packages/"
running=$(powershell -NoProfile -Command '(Start-Process ping "-n 5 127.0.0.1" -WindowStyle Hidden -PassThru).Id' | tr -d '\r')
"$updating/Update.exe" apply --silent --norestart --waitPid "$running" --package "$(cygpath -w "$updating/packages/OriginalSin-999.0.0-full.nupkg")"
settled grep -F '<version>999.0.0</version>' "$updating/current/sq.version"
settled is_offered "$updating_opens"
uninstall_updating
settled is_gone "$updating/current/original-sin.exe"

echo "both, and the self-updating one goes first"
install_classic
install_updating
is_offered "$classic_opens"
uninstall_updating
is_offered "$classic_opens"
test -f "$classic/original-sin.exe"
test -f "$menu/Original Sin.lnk"

echo "both, and the classic one goes first"
install_updating
uninstall_classic
test -f "$updating/current/original-sin.exe"
test -f "$menu/gsharad007/Original Sin.lnk"
"$updating/current/original-sin.exe" &
settled is_offered "$updating_opens"
taskkill /F /IM original-sin.exe || echo "it has already ended"
uninstall_updating
settled is_gone "$updating/current/original-sin.exe"
