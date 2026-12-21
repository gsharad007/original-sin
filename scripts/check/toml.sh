#!/usr/bin/env bash
# usage: scripts/check/toml.sh (fails on a TOML file taplo would reformat or rejects)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
mapfile -t files < <(tracked '*.toml')
[ ${#files[@]} -gt 0 ] || { echo "skip: no TOML files"; exit 0; }
need taplo
bad=0
RUST_LOG=warn taplo fmt --check "${files[@]}" || { echo "unformatted TOML above: taplo fmt <file>"; bad=1; }
RUST_LOG=warn taplo lint "${files[@]}" || bad=1
exit $bad
