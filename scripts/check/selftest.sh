#!/usr/bin/env bash
# usage: scripts/check/selftest.sh [--changed base] [check] (each check must pass a clean copy and fail every case in quality/planted.txt with its expected output; with --changed, proves the checks changed since base and skips when no check or config changed)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
root=$(pwd)
# WHY: a script that some checks run shapes those alone; one that none names cannot change what a check does
using() { grep -lwF -- "$1" scripts/check/*.sh | sed -E 's|.*/(.*)\.sh$|\1|'; }
only=() chosen=no
if [ "${1:-}" = --changed ]; then
  base=${2:?usage: scripts/check/selftest.sh [--changed base] [check]}
  shift 2
  if git rev-parse --verify --quiet "$base^{commit}" > /dev/null && fork=$(git merge-base "$base" HEAD); then
    every=no
    changed=$(git diff --name-only --no-renames "$fork" && git ls-files --others --exclude-standard)
    while IFS= read -r f; do
      case $f in
        scripts/check/selftest.sh | scripts/lib.sh) every=yes ;;
        scripts/check/*.sh) name=${f#scripts/check/} && only+=("${name%.sh}") ;;
        scripts/test_*.py) only+=(python) ;;
        scripts/*) mapfile -t -O "${#only[@]}" only < <(using "${f##*/}" || [ $? -eq 1 ]) ;;
        quality/planted.txt) mapfile -t -O "${#only[@]}" only < <(git diff -U0 "$fork" -- "$f" | awk -F'\t' 'NF > 1 && /^[+-][a-z]/ { print substr($1, 2) }') ;;
        quality/ratchet.txt | quality/coverage.txt | quality/levels.txt | quality/mutants.txt | quality/deps.txt | quality/api/*) ;;
        .github/workflows/*) only+=(actions wiring) ;;
        quality/* | .cargo/* | .config/*) every=yes ;;
        */* | *.md | Cargo.toml | Cargo.lock) ;;
        *) every=yes ;;
      esac
    done <<< "$changed"
    [ "$every" = yes ] && only=()
    [ "$every" = yes ] || [ ${#only[@]} -gt 0 ] || { echo "skip: no check or config changed since $base"; exit 0; }
    [ "$every" = yes ] || chosen=yes
  fi
fi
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
if [ -n "${1:-}" ]; then
  only=("$1")
elif [ "$chosen" = yes ]; then
  mapfile -t only < <(printf '%s\n' "${only[@]}" | grep -xF -f <(printf '%s\n' "${checks[@]}") | sort -u || [ $? -eq 1 ])
  [ ${#only[@]} -gt 0 ] || { echo "skip: no changed check has a planted case"; exit 0; }
fi
wanted() { [ ${#only[@]} -eq 0 ] || grep -qxF -- "$1" < <(printf '%s\n' "${only[@]}"); }
for check in "${checks[@]}"; do
  wanted "$check" || continue
  run "$check" "$clean" || { echo "$check fails on a clean tree, so its planted cases prove nothing (log below)"; cat "$clean.$check.log"; bad=1; }
done
while IFS=$'\t' read -r check path content expect; do
  [ -n "$check" ] || continue
  wanted "$check" || continue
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
