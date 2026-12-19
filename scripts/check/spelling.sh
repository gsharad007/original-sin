#!/usr/bin/env bash
# usage: scripts/check/spelling.sh (fails on a misspelling typos finds; words it should accept go in _typos.toml)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
need typos
typos --format brief || { echo "misspellings above: fix them, or add a real word to _typos.toml"; exit 1; }
