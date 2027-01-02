#!/usr/bin/env bash
# usage: scripts/check/test.sh [--debug | --affected base] (fails on a failing test in a debug or release build, every feature on, or a test only one of them runs; --debug runs the debug build alone; --affected runs the debug build of the crates a change since base reaches; nextest runs the tests, cargo test the doc tests and those with their own harness)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
[ -f Cargo.toml ] || { echo "skip: no Cargo.toml"; exit 0; }
need cargo-nextest
# WHY: a test with its own harness (harness = false) does not answer nextest's --list, so cargo test runs it
mapfile -t own < <(awk '/^\[/ { t = /^\[\[test\]\]/; name = "" } t && $1 == "name" { gsub(/"/, "", $3); name = $3 }
  t && $1 == "harness" && $3 == "false" { print name }' crates/*/Cargo.toml | sort -u)
picked=(--workspace)
dirs=(crates/*)
libs=yes
if [ "${1:-}" = --affected ]; then
  base=${2:?usage: scripts/check/test.sh --affected <base>}
  # WHY: Python on Windows ends lines with CR LF
  reached=$(scripts/workspace.py affected "$base" | tr -d '\r')
  [ -n "$reached" ] || { echo "skip: no crate reached by a change since $base"; exit 0; }
  if [ "$reached" != "*" ]; then
    mapfile -t picked < <(awk '{ print "-p"; print }' <<< "$reached")
    members=$(scripts/workspace.py crates | tr -d '\r')
    mapfile -t dirs < <(awk -F'\t' 'NR == FNR { want[$1] = 1; next } $1 in want { print $2 }' <(echo "$reached") <(echo "$members"))
    # WHY: cargo test --doc fails where no picked crate has a library
    held=$(scripts/workspace.py libs | tr -d '\r' | grep -xF -f <(echo "$reached") || [ $? -eq 1 ])
    [ -n "$held" ] || libs=no
  fi
fi
filter="all()"
named=()
for test in "${own[@]}"; do
  filter="$filter - binary($test)"
  # WHY: cargo refuses a --test that no picked crate has
  for dir in "${dirs[@]}"; do
    if grep -qx "name = \"$test\"" "$dir/Cargo.toml"; then named+=(--test "$test"); break; fi
  done
done
# WHY: a release links the whole app as one, minutes for each test program; test-shipped.sh tests that build
export CARGO_PROFILE_RELEASE_LTO=${CARGO_PROFILE_RELEASE_LTO:-thin}
cargo=("${picked[@]}" --all-features --locked)
run() {
  cargo nextest run --no-fail-fast --no-tests=pass "${cargo[@]}" "$@" -E "$filter"
  [ $libs = no ] || cargo test "${cargo[@]}" "$@" --doc
  [ ${#named[@]} -eq 0 ] || cargo test "${cargo[@]}" "$@" "${named[@]}"
}
listed() {
  cargo nextest list "${cargo[@]}" "$@" -E "$filter" --message-format oneline 2> /dev/null
  cargo test "${cargo[@]}" "$@" --doc -- --list 2> /dev/null | grep ': test$' | sed -E 's/ - line [0-9]+//'
}
run
[ -z "${1:-}" ] || exit 0
run --release
diffs=$(mktemp)
trap 'rm -f "$diffs"' EXIT
if ! diff <(listed | sort) <(listed --release | sort) > "$diffs"; then
  echo "tests that run in one profile but not the other (< debug, > release): gate on a feature, not on debug_assertions"
  cat "$diffs"
  exit 1
fi
