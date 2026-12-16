#!/usr/bin/env bash
# usage: scripts/build-release.sh <label> <os> [exe-suffix] (builds the workspace for release with its dependency list embedded, checks its hardening, then packages it with SBOMs into dist/)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
scripts/setup-rust.sh
need cargo-auditable cargo-cyclonedx
cargo auditable build --release --workspace --locked
mapfile -t bins < <(scripts/workspace.py bins)
exes=()
for bin in "${bins[@]}"; do exes+=("target/release/$bin"); done
[ ${#exes[@]} -eq 0 ] || scripts/check/hardening.sh "${exes[@]}"
scripts/package.sh "$@"
