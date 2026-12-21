#!/usr/bin/env bash
# usage: scripts/check/snapshots.sh [--update] (fails when a library's public API or what each crate builds on differs from quality/api and quality/deps.txt)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
[ -f Cargo.toml ] || { echo "skip: no Cargo.toml"; exit 0; }
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
case ${1:-} in
  --update) update=yes ;;
  "") update=no ;;
  *) echo "usage: scripts/check/snapshots.sh [--update]"; exit 2 ;;
esac
need cargo-public-api
nightly=$(tr -d '[:space:]' < quality/nightly.txt)
rustup toolchain install "$nightly" --profile minimal > /dev/null
now=$(mktemp -d)
trap 'rm -rf "$now"' EXIT
mkdir -p "$now/api" "$now/was"
scripts/workspace.py deps > "$now/deps.txt"
for lib in $(scripts/workspace.py libs); do
  cargo "+$nightly" public-api -p "$lib" --all-features -ss > "$now/api/$lib.txt" 2> "$now/log" || { cat "$now/log"; exit 1; }
done
if [ "$update" = yes ]; then
  rm -rf quality/api
  cp -r "$now/api" quality/api
  if [ -s "$now/deps.txt" ]; then cp "$now/deps.txt" quality/deps.txt; else rm -f quality/deps.txt; fi
  echo "snapshots rewritten: commit them with the change that moved them"
  exit 0
fi
[ ! -d quality/api ] || cp -r quality/api/. "$now/was/"
deps=/dev/null
[ ! -f quality/deps.txt ] || deps=quality/deps.txt
bad=0
diff -u --label quality/deps.txt --label now "$deps" "$now/deps.txt" || bad=1
diff -ruN "$now/was" "$now/api" | sed "s|$now/was|quality/api|; s|$now/api|now|" || bad=1
[ "$bad" = 0 ] || echo "the public API or dependencies above moved: if meant, run scripts/check/snapshots.sh --update and commit the snapshots with the change"
exit $bad
