#!/usr/bin/env bash
# usage: scripts/system-deps.sh (on Linux installs the sound library the app builds against, and the software graphics and ffmpeg its tests use, then has the tests that need them required; on Windows installs unzip, which installing cargo tools needs, if it is missing, and with --tests ffmpeg for the tests)
set -euo pipefail
case "$(uname -s)" in
  Linux)
    sudo apt-get update -q
    sudo apt-get install -y -q --no-install-recommends libasound2-dev libegl1 libegl-mesa0 libgl1-mesa-dri ffmpeg
    if [ -n "${GITHUB_ENV:-}" ]; then printf 'SIN_REQUIRE_%s=1\n' GPU FFMPEG >> "$GITHUB_ENV"; fi
    ;;
  MINGW* | MSYS*)
    command -v unzip || choco install unzip --yes --no-progress --require-checksums
    [ "${1:-}" = "--tests" ] || exit 0
    for wait in 10 30 60 0; do
      choco install ffmpeg --yes --no-progress --require-checksums && break
      [ "$wait" -gt 0 ] || { echo "ffmpeg cannot be installed"; exit 1; }
      sleep "$wait"
    done
    # WHY: Chocolatey puts a launcher on the PATH, and stopping that would leave the real ffmpeg running
    real=$(find "$(cygpath "${ChocolateyInstall:-C:/ProgramData/chocolatey}")/lib/ffmpeg" -name ffprobe.exe -print -quit)
    [ -n "$real" ] || { echo "ffprobe.exe is not where Chocolatey unpacks ffmpeg"; exit 1; }
    if [ -n "${GITHUB_ENV:-}" ]; then
      cygpath -w "$(dirname "$real")" >> "$GITHUB_PATH"
      echo "SIN_REQUIRE_FFMPEG=1" >> "$GITHUB_ENV"
    fi
    ;;
  *) echo "skip: nothing to install on $(uname -s)" ;;
esac
