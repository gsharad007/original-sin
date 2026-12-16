#!/usr/bin/env bash
# usage: scripts/check/hardening.sh [binary...] (fails on a Linux release binary that is not PIE, lacks full RELRO or has an executable stack)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
[ "$(uname -s)" = Linux ] || { echo "skip: ELF checks run on Linux"; exit 0; }
need readelf
exes=("$@")
if [ ${#exes[@]} -eq 0 ]; then
  [ -f Cargo.toml ] || { echo "skip: no Cargo.toml"; exit 0; }
  mapfile -t bins < <(scripts/workspace.py bins)
  [ ${#bins[@]} -gt 0 ] || { echo "skip: no binaries in the workspace"; exit 0; }
  cargo build --release --workspace --locked --quiet
  for bin in "${bins[@]}"; do exes+=("${CARGO_TARGET_DIR:-target}/release/$bin"); done
fi
bad=0
for exe in "${exes[@]}"; do
  header=$(readelf -hW "$exe") segments=$(readelf -lW "$exe") dynamic=$(readelf -dW "$exe")
  grep -q 'Type: *DYN' <<< "$header" || { echo "$exe: not a position-independent executable"; bad=1; }
  grep -q 'GNU_RELRO' <<< "$segments" || { echo "$exe: no RELRO segment"; bad=1; }
  grep -qE '\(FLAGS\).*BIND_NOW|\(FLAGS_1\).*NOW' <<< "$dynamic" || { echo "$exe: lazy binding, so RELRO is partial"; bad=1; }
  grep -E 'GNU_STACK' <<< "$segments" | grep -E ' RW +(0x)?[0-9a-f]+$' >/dev/null || { echo "$exe: executable or missing GNU_STACK"; bad=1; }
done
[ "$bad" = 0 ] || echo "a hardening flag above is off: remove the linker or rustc flag that turns it off"
exit $bad
