#!/usr/bin/env bash
# usage: scripts/check/toolchain.sh
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
[ -f Cargo.toml ] || { echo "skip: no Cargo.toml"; exit 0; }
active=$(rustup show active-toolchain)
case $active in
  *rust-toolchain.toml*) ;;
  *) echo "rust-toolchain.toml does not pick the toolchain: $active (rustup override unset)"; exit 1 ;;
esac
pinned=$(sed -n 's/^channel = "\(.*\)"/\1/p' rust-toolchain.toml)
case $(rustc -V) in
  "rustc $pinned "*) ;;
  *) echo "rust-toolchain.toml pins $pinned, but rustc is $(rustc -V)"; exit 1 ;;
esac
