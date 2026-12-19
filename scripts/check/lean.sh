#!/usr/bin/env bash
# usage: scripts/check/lean.sh (fails on sorry or admit, trusted code outside quality/axioms.txt, a failing lake build or warning, a claimed theorem resting on an axiom outside quality/lean-axioms.txt, or a committed test vector file its lean_exe no longer prints)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
mapfile -t proofs < <(git ls-files --cached --others --exclude-standard '*.lean')
[ ${#proofs[@]} -gt 0 ] || { echo "skip: no Lean files"; exit 0; }
bad=0
if grep -nwE 'sorry|admit|sorryAx' "${proofs[@]}"; then
  echo "placeholders above: finish the proof or drop the claim"; bad=1
fi
reviewed=""
[ ! -f quality/axioms.txt ] || reviewed=$(awk 'NF && !/^#/ { print $1 }' quality/axioms.txt)
for f in "${proofs[@]}"; do
  if grep -qxF "$f" <<< "$reviewed"; then continue; fi
  if grep -nHE '^\s*(private |protected )?axiom\b|\b(native_decide|bv_decide|implemented_by|extern)\b' "$f"; then
    echo "trusted code above: prove it in the kernel, or list $f with the reason in quality/axioms.txt"; bad=1
  fi
done
project=""
for dir in . proofs; do
  if [ -f "$dir/lakefile.lean" ] || [ -f "$dir/lakefile.toml" ]; then project=$dir; break; fi
done
if [ -n "$project" ]; then
  for pin in lean-toolchain lake-manifest.json; do
    [ -f "$project/$pin" ] || { echo "$project/$pin is missing: pin Lean and lock the proof dependencies"; bad=1; }
  done
  command -v lake > /dev/null || { echo "lake is missing: scripts/setup-lean.sh installs elan, which reads lean-toolchain"; exit 1; }
  (cd "$project" && lake build --wfail) || bad=1
  claimed=$(grep -Ev '^(#|$)' quality/theorems.txt || [ $? -eq 1 ])
  [ -n "$claimed" ] || { echo "quality/theorems.txt lists no theorem: list each one the project claims"; bad=1; }
  audit=$(mktemp -d)
  trap 'rm -rf "$audit"' EXIT
  scripts/lean_axioms.py source quality/theorems.txt > "$audit/Audit.lean"
  (cd "$project" && lake env lean "$audit/Audit.lean") > "$audit/out" 2>&1 || { cat "$audit/out"; bad=1; }
  scripts/lean_axioms.py check quality/theorems.txt quality/lean-axioms.txt "$audit/out" || bad=1
  if [ -f "$project/lakefile.toml" ]; then
    while IFS= read -r exe; do
      [ -f "$project/$exe.txt" ] || continue
      (cd "$project" && lake exe "$exe") > "$audit/$exe.txt" || bad=1
      diff -u "$project/$exe.txt" "$audit/$exe.txt" || { echo "$project/$exe.txt is stale: run lake exe $exe > $exe.txt in $project"; bad=1; }
    done < <(awk '/^\[\[lean_exe\]\]/ { exe = 1; next } exe && /^name = / { gsub(/"/, "", $3); print $3; exe = 0 }' "$project/lakefile.toml")
  fi
fi
exit $bad
