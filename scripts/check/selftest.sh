#!/usr/bin/env bash
# usage: scripts/check/selftest.sh [check] (each check must pass a clean copy and fail every case in quality/planted.txt with its expected output)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
root=$(pwd)
scratch=$(mktemp -d)
trap 'rm -rf "$scratch"' EXIT
export CARGO_TARGET_DIR=$scratch/target
export PATH="$root/.tools/bin:$root/quality/node/node_modules/.bin:$PATH"
copy() {
  local into=$1
  mkdir -p "$into"
  git ls-files -z --cached --others --exclude-standard | while IFS= read -r -d '' f; do
    [ -e "$f" ] || continue
    mkdir -p "$into/$(dirname "$f")"
    cp -p "$f" "$into/$f"
  done
  git -C "$into" init -q -b main
  git -C "$into" add -A
  git -C "$into" -c user.name=owner -c user.email=owner@example.com commit -q -m "Start"
}
plant() {
  local into=$1 path=$2 content=$3
  case $path in
    commit:*) git -C "$into" -c user.name=owner -c user.email=owner@example.com commit -q --allow-empty -m "$(printf '%b' "$content")" ;;
    env:*) printf '%s=%b\n' "${path#env:}" "$content" >> "$into.env" ;;
    sh:) (cd "$into" && bash -c "$content") > "$into.plant.log" 2>&1 || { echo "planting failed: $content"; cat "$into.plant.log"; return 1; } ;;
    *) mkdir -p "$into/$(dirname "$path")"; printf '%b' "$content" > "$into/$path"; git -C "$into" add -f "$path" ;;
  esac
}
run() {
  local check=$1 into=$2
  local args=() envs=()
  [ "$check" != commits ] || args=(HEAD~1)
  [ ! -f "$into.env" ] || mapfile -t envs < "$into.env"
  (cd "$into" && env "${envs[@]}" "scripts/check/$check.sh" "${args[@]}") > "$into.$check.log" 2>&1
}
bad=0 n=0
clean=$scratch/clean
copy "$clean"
plant "$clean" commit: "Checking the checks"
plant "$clean" env:PR_TITLE "Checking the checks"
plant "$clean" env:PR_BODY "Each check fails on its planted case"
mapfile -t checks < <(cut -f1 "$root/quality/planted.txt" | sort -u)
for check in "${checks[@]}"; do
  [ -z "${1:-}" ] || [ "$1" = "$check" ] || continue
  run "$check" "$clean" || { echo "$check fails on a clean tree, so its planted cases prove nothing (log below)"; cat "$clean.$check.log"; bad=1; }
done
while IFS=$'\t' read -r check path content expect; do
  [ -n "$check" ] || continue
  [ -z "${1:-}" ] || [ "$1" = "$check" ] || continue
  n=$((n + 1))
  case=$scratch/case$n
  copy "$case"
  plant "$case" "$path" "$content" || { bad=1; continue; }
  if run "$check" "$case"; then
    echo "$check passed on planted $path: the check cannot fail"; bad=1
  elif [ -z "${expect:-}" ] || ! grep -qF -- "$expect" "$case.$check.log"; then
    echo "$check failed on planted $path, but without the expected output \"${expect:-}\" (log below)"; cat "$case.$check.log"; bad=1
  fi
done < "$root/quality/planted.txt"
echo "$n planted violations tried"
exit $bad
