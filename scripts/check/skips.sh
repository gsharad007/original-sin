#!/usr/bin/env bash
# usage: scripts/check/skips.sh
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
found=$(git ls-files -z '*.rs' ':!examples/*' ':!*/examples/*' | xargs -0 -r grep -Pzo -l 'eprintln!\([^;]*\);\s*return\b' || [ $? -eq 123 ])
[ -z "$found" ] || { echo "$found"; echo "a test above skips silently: fail with expect or assert, or mark it #[ignore] with the reason"; exit 1; }
