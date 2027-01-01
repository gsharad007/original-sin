#!/usr/bin/env bash
# usage: scripts/check/editorconfig.sh (fails on a file that breaks .editorconfig: indentation, line endings, final newline, charset; the binaries in quality/binaries.txt aside)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
listed=()
if [ -f quality/binaries.txt ]; then mapfile -t listed < <(awk '!/^#/ { print $1 }' quality/binaries.txt); fi
mapfile -t files < <(tracked . ':!vendor' | grep -vxF -f <(printf '%s\n' "${listed[@]}"))
need ec
ec "${files[@]}" || { echo "files above break .editorconfig: indent with spaces, end with one newline"; exit 1; }
