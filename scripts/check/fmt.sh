#!/usr/bin/env bash
# usage: scripts/check/fmt.sh
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
[ -f Cargo.toml ] || { echo "skip: no Cargo.toml"; exit 0; }
cargo fmt --all --check
mapfile -t files < <(git ls-files --cached --others --exclude-standard '*.rs' ':!vendor')
scripts/short-else.py "${files[@]}" || { echo "run scripts/short-else.py --fix on them"; exit 1; }
