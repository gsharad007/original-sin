#!/usr/bin/env bash
# usage: source scripts/lib.sh (tracked lists files git sees that exist; need fails when a tool is missing)
set -euo pipefail
for bin in .tools/bin .tools/Scripts quality/node/node_modules/.bin "$HOME/go/bin"; do
  case $bin in /*) ;; *) bin="$PWD/$bin" ;; esac
  [ ! -d "$bin" ] || PATH="$bin:$PATH"
done
# WHY: elan is the fallback for lake and lean, so a lake already on PATH comes first
[ ! -d "$HOME/.elan/bin" ] || PATH="$PATH:$HOME/.elan/bin"
tracked() {
  local f
  while IFS= read -r f; do
    if [ -e "$f" ]; then printf '%s\n' "$f"; fi
  done < <(git ls-files --cached --others --exclude-standard -- "$@")
}
need() {
  local tool
  for tool in "$@"; do
    command -v "$tool" > /dev/null || { echo "$tool is missing: scripts/setup.sh installs it"; exit 1; }
  done
}
crates_at_least() {
  [ -f quality/levels.txt ] || return 0
  awk -v least="$1" 'NF == 2 && $2 ~ /^L[0-4]$/ && substr($2, 2) + 0 >= least { print $1 }' quality/levels.txt
}
crate_dir() {
  scripts/workspace.py crates | awk -F'\t' -v c="$1" '$1 == c { print $2 }'
}
