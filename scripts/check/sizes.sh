#!/usr/bin/env bash
# usage: scripts/check/sizes.sh
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
mapfile -t files < <(git ls-files --cached --others --exclude-standard '*.rs' ':!vendor')
[ ${#files[@]} -gt 0 ] || exit 0
long=$(wc -l "${files[@]}" | awk '$2 != "total" && $1 > 500 { print $2 ": " $1 " lines (cap 500)" }')
[ -z "$long" ] || { echo "$long"; echo "split the files above by concept"; exit 1; }
blocks=$(awk 'FNR == 1 { depth = 0 }
  /^ *(pub(\([a-z]+\))? )?(impl|struct|enum|trait|union)[ <]/ && /\{$/ {
    depth++; pad[depth] = substr($0, 1, match($0, /[^ ]/) - 1); start[depth] = FNR; next }
  depth > 0 && $0 == pad[depth] "}" {
    if (FNR - start[depth] + 1 > 200) print FILENAME ":" start[depth] ": " FNR - start[depth] + 1 " lines (cap 200)"
    depth-- }' "${files[@]}")
[ -z "$blocks" ] || { echo "$blocks"; echo "move methods out with scripts/move-methods.py"; exit 1; }
