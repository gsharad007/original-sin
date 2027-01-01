#!/usr/bin/env bash
# usage: scripts/check/complexity.sh (fails on cyclomatic complexity over 10 in Rust or C++, or a C++ function over 20 lines or 5 parameters)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
mapfile -t rust < <(tracked '*.rs' ':!**/tests/**' ':!**/tests.rs' ':!**/benches/**' ':!fuzz/**' ':!vendor/**')
mapfile -t cpp < <(tracked '*.h' '*.hpp' '*.inl' '*.c' '*.cc' '*.cpp' '*.cxx' ':!**/ThirdParty/**' ':!**/Tests/**' ':!*.spec.cpp')
[ $((${#rust[@]} + ${#cpp[@]})) -gt 0 ] || { echo "skip: no Rust or C++ code"; exit 0; }
need lizard
bad=0
[ ${#rust[@]} -eq 0 ] || lizard --warnings_only --CCN 10 "${rust[@]}" || bad=1
[ ${#cpp[@]} -eq 0 ] || lizard --warnings_only --CCN 10 -T nloc=20 --arguments 5 "${cpp[@]}" || bad=1
[ "$bad" -eq 0 ] || echo "functions above: split by concept until each is under the caps"
exit $bad
