#!/usr/bin/env bash
# usage: scripts/check/unsafe.sh (fails on a crate root without #![forbid(unsafe_code)] unless quality/deviations.txt records unsafe_code for the crate)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
[ -f Cargo.toml ] || { echo "skip: no Cargo.toml"; exit 0; }
bad=0
while IFS=$'\t' read -r name root; do
  recorded=no
  awk -F'\t' -v c="$name" '$1 == "unsafe_code" && $2 == c { found = 1 } END { exit !found }' quality/deviations.txt && recorded=yes
  if grep -qxF '#![forbid(unsafe_code)]' "$root"; then
    [ "$recorded" = no ] || { echo "$name: $root forbids unsafe code; remove its unsafe_code record from quality/deviations.txt"; bad=1; }
  elif [ "$recorded" = no ]; then
    echo "$name: $root lacks #![forbid(unsafe_code)]; add it, or record why the crate needs unsafe in quality/deviations.txt"; bad=1
  fi
done < <(scripts/workspace.py roots)
exit $bad
