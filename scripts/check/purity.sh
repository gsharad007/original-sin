#!/usr/bin/env bash
# usage: scripts/check/purity.sh (fails when a core crate, one not in quality/shell-crates.txt, builds on I/O or a shell crate, or reads the clock, environment, files, network or console)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
[ -f Cargo.toml ] || { echo "skip: no Cargo.toml"; exit 0; }
listed() { grep -v -e '^#' -e '^$' "$1" || [ $? -eq 1 ]; }
bad=0
crates=$(scripts/workspace.py crates | cut -f1)
shell=$(listed quality/shell-crates.txt)
for name in $shell; do
  grep -qxF -- "$name" <<< "$crates" || { echo "quality/shell-crates.txt: $name is not a crate of the workspace"; bad=1; }
done
core=$(grep -vxF -f <(printf '%s\n' "$shell" | sed '/^$/d') <<< "$crates" || [ $? -eq 1 ])
banned=$( (listed quality/io-crates.txt; printf '%s\n' "$shell") | sed '/^$/d')
while IFS=$'\t' read -r name dep; do
  grep -qxF -- "$name" <<< "$core" || continue
  if grep -qxF -- "$dep" <<< "$banned"; then
    echo "$name is core but builds on $dep: move the I/O into a crate listed in quality/shell-crates.txt"
    bad=1
  fi
done < <(scripts/workspace.py deps)
[ -n "$core" ] || exit $bad
conf=$(mktemp -d)
trap 'rm -rf "$conf"' EXIT
cat clippy.toml quality/purity.toml > "$conf/clippy.toml"
packages=()
for name in $core; do packages+=(-p "$name"); done
CLIPPY_CONF_DIR=$conf cargo clippy "${packages[@]}" --all-features --locked \
  --target-dir "${CARGO_TARGET_DIR:-target}/purity" -- \
  -D clippy::disallowed_methods -D clippy::disallowed_types -D clippy::disallowed_macros || bad=1
exit $bad
