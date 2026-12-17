#!/usr/bin/env bash
# usage: scripts/check/test.sh (fails on a failing test in a debug or release build, every feature on, or a test only one of them runs)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
[ -f Cargo.toml ] || { echo "skip: no Cargo.toml"; exit 0; }
logs=$(mktemp -d)
trap 'rm -rf "$logs"' EXIT
# WHY: CI sets CARGO_TERM_COLOR=always, and cargo colours its Running lines
summary() { sed -E $'s/\033\\[[0-9;]*m//g' "$1" | grep -E '^(running [0-9]+ tests?|\s+(Running|Doc-tests) .*)$' | sed -E 's/^\s+//; s/ \(.*\)$//'; }
cargo test --workspace --all-features --locked 2>&1 | tee "$logs/debug"
cargo test --workspace --all-features --locked --release 2>&1 | tee "$logs/release"
if ! diff <(summary "$logs/debug") <(summary "$logs/release") > "$logs/diff"; then
  echo "tests that run in one profile but not the other (< debug, > release): gate on a feature, not on debug_assertions"
  cat "$logs/diff"
  exit 1
fi
