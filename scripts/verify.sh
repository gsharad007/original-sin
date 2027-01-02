#!/usr/bin/env bash
# usage: scripts/verify.sh [commit|fast|full|deep|all] [base-ref]
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
group=${1:-full}
base=${2:-$(default_base)}
fast="fmt ascii markers comments prose logging modes shell python actions sizes skips spaces wiring changelog pr secrets spelling toml markdown yaml editorconfig complexity dupes patterns semgrep deviations pins"
full="$fast selftest toolchain msrv levels unsafe clippy purity test doc fuzz coverage ratchet machete deny audit vet semver snapshots miri loom lean mutants"
deep="fuzz mutants kani reproducible hardening scorecard"
staged() { grep -qE "$1" <<< "$files"; }
commit_checks() {
  local files picked="ascii markers comments prose spaces secrets spelling editorconfig"
  files=$(git diff --cached --name-only --no-renames --diff-filter=AM)
  ! staged '(\.sh$|^\.githooks/)' || picked+=" shell modes"
  ! staged '\.py$' || picked+=" python"
  ! staged '\.md$' || picked+=" markdown"
  ! staged '\.rs$' || picked+=" fmt logging sizes skips"
  ! staged '\.toml$' || picked+=" toml"
  ! staged '\.ya?ml$' || picked+=" yaml"
  ! staged '^\.github/workflows/' || picked+=" actions"
  echo "$picked"
}
case "$group" in
  commit) checks=$(commit_checks) ;;
  fast) checks=$fast ;;
  full) checks=$full ;;
  deep) checks=$deep ;;
  all) checks=$(tr ' ' '\n' <<< "$full $deep" | awk '!seen[$0]++' | tr '\n' ' ') ;;
  *) echo "unknown group $group: use commit, fast, full, deep or all"; exit 2 ;;
esac
known=no
if [ "$group" != commit ] && git rev-parse --verify --quiet "$base^{commit}" > /dev/null; then known=yes; checks="commits $checks"; fi
for check in $checks; do
  echo "== $check"
  case $check:$group:$known in
    commits:*) scripts/check/commits.sh "$base" ;;
    selftest:full:yes) scripts/check/selftest.sh --changed "$base" ;;
    mutants:full:yes) scripts/check/mutants.sh --diff "$base" ;;
    fuzz:full:*) scripts/check/fuzz.sh 10 ;;
    fuzz:*) scripts/check/fuzz.sh 300 ;;
    *) "scripts/check/$check.sh" ;;
  esac
done
echo "== all of: $checks"
