#!/usr/bin/env bash
# usage: scripts/check/vet.sh (fails on a third-party crate in Cargo.lock that supply-chain/ neither audits nor exempts)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
[ -f Cargo.toml ] || { echo "skip: no Cargo.toml"; exit 0; }
third=$(grep -c '^source = ' Cargo.lock) || [ $? -eq 1 ]
[ "${third:-0}" -gt 0 ] || { echo "skip: no third-party crates in Cargo.lock"; exit 0; }
need cargo-vet
[ -f supply-chain/config.toml ] || { echo "no supply-chain/: run cargo vet init, import audits with cargo vet import, and commit supply-chain/"; exit 1; }
cargo vet --locked
