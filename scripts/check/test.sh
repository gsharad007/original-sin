#!/usr/bin/env bash
# usage: scripts/check/test.sh (fails on a failing test in a debug or release build, every feature on, or a test only one of them runs; nextest runs the tests, cargo test the doc tests and those with their own harness)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
[ -f Cargo.toml ] || { echo "skip: no Cargo.toml"; exit 0; }
need cargo-nextest
# WHY: a test with its own harness (harness = false) does not answer nextest's --list, so cargo test runs it
mapfile -t own < <(awk '/^\[/ { t = /^\[\[test\]\]/; name = "" } t && $1 == "name" { gsub(/"/, "", $3); name = $3 }
  t && $1 == "harness" && $3 == "false" { print name }' crates/*/Cargo.toml | sort -u)
filter="all()"
named=()
for test in "${own[@]}"; do filter="$filter - binary($test)"; named+=(--test "$test"); done
# WHY: a release links the whole app as one, minutes for each test program; test-shipped.sh tests that build
export CARGO_PROFILE_RELEASE_LTO=${CARGO_PROFILE_RELEASE_LTO:-thin}
cargo=(--workspace --all-features --locked)
run() {
  cargo nextest run --no-fail-fast "${cargo[@]}" "$@" -E "$filter"
  cargo test "${cargo[@]}" "$@" --doc
  [ ${#named[@]} -eq 0 ] || cargo test "${cargo[@]}" "$@" "${named[@]}"
}
listed() {
  cargo nextest list "${cargo[@]}" "$@" -E "$filter" --message-format oneline 2> /dev/null
  cargo test "${cargo[@]}" "$@" --doc -- --list 2> /dev/null | grep ': test$' | sed -E 's/ - line [0-9]+//'
}
run
run --release
diffs=$(mktemp)
trap 'rm -f "$diffs"' EXIT
if ! diff <(listed | sort) <(listed --release | sort) > "$diffs"; then
  echo "tests that run in one profile but not the other (< debug, > release): gate on a feature, not on debug_assertions"
  cat "$diffs"
  exit 1
fi
