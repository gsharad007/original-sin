#!/usr/bin/env bash
# usage: scripts/check/dupes.sh (fails on a block of 3 or more lines and 50 or more tokens that appears twice in Rust or C++ source)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
mapfile -t files < <(tracked '*.rs' '*.h' '*.hpp' '*.cpp' '*.inl' ':!vendor' ':!**/ThirdParty/**' ':!quality/templates/**')
[ ${#files[@]} -gt 0 ] || { echo "skip: no Rust or C++ source"; exit 0; }
need jscpd
jscpd --min-lines 3 --min-tokens 50 --exit-code 1 --reporters console --no-colors "${files[@]}" || {
  echo "duplicated blocks above: extract each into one named function"
  exit 1
}
