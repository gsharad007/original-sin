#!/usr/bin/env bash
# usage: scripts/new-crate.sh <name> [L0..L4] (starts crates/<name> from quality/templates/crate: unit, property, BDD and bench tests)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
name=${1:-} level=${2:-L0}
[[ $name =~ ^[a-z][a-z0-9-]*$ ]] || { echo "usage: scripts/new-crate.sh <name> [L0..L4]; the name is lowercase words joined by -"; exit 2; }
[[ $level =~ ^L[0-4]$ ]] || { echo "the level is one of L0..L4"; exit 2; }
[ ! -e "crates/$name" ] || { echo "crates/$name exists"; exit 2; }
[ -f Cargo.toml ] || cp quality/workspace.toml Cargo.toml
snake=${name//-/_}
templates=quality/templates/crate
while IFS= read -r -d '' source; do
  relative=${source#"$templates"/}
  target="crates/$name/${relative//template_crate/$snake}"
  mkdir -p "$(dirname "$target")"
  sed -e "s/template-crate/$name/g" -e "s/template_crate/$snake/g" "$source" > "$target"
done < <(find "$templates" -type f -print0)
printf '%s %s\n' "$name" "$level" >> quality/levels.txt
[ "${level#L}" -lt 2 ] || printf '%s\n' "$name" >> quality/mutants.txt
cargo metadata --format-version 1 > /dev/null
cargo fmt -p "$name"
if [ -d supply-chain ]; then cargo vet --locked || echo "new dependencies above: audit or exempt each in supply-chain/"; else cargo vet init; fi
echo "crates/$name at $level: run scripts/check/snapshots.sh --update, then write the next failing scenario in crates/$name/features and make it pass"
