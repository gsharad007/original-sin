#!/usr/bin/env bash
# usage: scripts/system-deps.sh (on Linux installs the sound library the app builds against, and the software graphics and ffmpeg its tests use, then has the graphics tests required; on Windows installs unzip, which installing cargo tools needs, if it is missing)
set -euo pipefail
case "$(uname -s)" in
  Linux)
    sudo apt-get update -q
    sudo apt-get install -y -q --no-install-recommends libasound2-dev libegl1 libegl-mesa0 libgl1-mesa-dri ffmpeg
    if [ -n "${GITHUB_ENV:-}" ]; then echo "SIN_REQUIRE_GPU=1" >> "$GITHUB_ENV"; fi
    ;;
  MINGW* | MSYS*) command -v unzip || choco install unzip --yes --no-progress ;;
  *) echo "skip: nothing to install on $(uname -s)" ;;
esac
