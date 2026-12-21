#!/usr/bin/env bash
# usage: scripts/lock-tools.sh [output] (compiles quality/requirements.in, with quality/overrides.txt, into quality/requirements.txt or output, each package with its hashes)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
need uv
out=${1:-quality/requirements.txt}
uv pip compile --quiet --generate-hashes --universal --python-version 3.12 \
  --override quality/overrides.txt --custom-compile-command scripts/lock-tools.sh quality/requirements.in -o "$out"
