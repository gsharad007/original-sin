#!/usr/bin/env bash
# usage: scripts/check/spaces.sh
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
found=$(git grep -nE '"[^"]*[^ "] {4,}[^ "][^"]*"' -- '*.rs' '*.slint' ':!vendor' || [ $? -eq 1 ])
[ -z "$found" ] || { echo "$found"; echo "a text above has a gap of spaces: end the line with \\ to continue the literal"; exit 1; }
