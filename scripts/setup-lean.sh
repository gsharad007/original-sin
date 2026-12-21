#!/usr/bin/env bash
# usage: scripts/setup-lean.sh (installs elan, checked against its published hash, which then installs the Lean that lean-toolchain pins)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
version=4.5.0
sha=797beeb1244d07a6887942f85b32b5c03339c5a69adbb24ffa6ca747eb6bd5e4
elan="$HOME/.elan/bin"
if [ ! -x "$elan/elan" ]; then
  download=$(mktemp -d)
  trap 'rm -rf "$download"' EXIT
  curl --fail --location --retry 5 --silent --show-error --output "$download/elan.tar.gz" \
    "https://github.com/leanprover/elan/releases/download/v$version/elan-x86_64-unknown-linux-gnu.tar.gz"
  echo "$sha  $download/elan.tar.gz" | sha256sum --check --quiet
  tar -xzf "$download/elan.tar.gz" -C "$download"
  "$download/elan-init" -y --no-modify-path --default-toolchain none
fi
if [ -n "${GITHUB_PATH:-}" ]; then echo "$elan" >> "$GITHUB_PATH"; fi
for project in . proofs; do
  if [ -f "$project/lean-toolchain" ]; then (cd "$project" && "$elan/lake" --version); fi
done
