#!/usr/bin/env bash
# usage: scripts/check/ratchet.sh [--lower | --list]
set -euo pipefail
export LC_ALL=C
cd "$(git rev-parse --show-toplevel)"
[ -f Cargo.toml ] || { echo "skip: no Cargo.toml"; exit 0; }
baseline=quality/ratchet.txt
mapfile -t files < <(git ls-files --cached --others --exclude-standard '*.rs' ':!vendor')
[ ${#files[@]} -gt 0 ] || { echo "skip: no Rust files"; exit 0; }

# WHY: a separate target dir, because clippy does not rebuild when only its config changes
lints() {
  local out
  # WHY: CI sets CARGO_TERM_COLOR=always, and colour codes hide the warnings from grep
  out=$(CLIPPY_CONF_DIR=quality/defaults CARGO_TARGET_DIR="${CARGO_TARGET_DIR:-target}/ratchet" \
    cargo clippy --workspace --lib --bins --all-features --locked --color never --message-format=short -- \
    -W clippy::too_many_lines -W clippy::too_many_arguments \
    -W clippy::excessive_nesting 2>&1) || { printf '%s\n' "$out" >&2; echo "ratchet: clippy failed" >&2; return 1; }
  # WHY: Windows prints paths with backslashes and CRLF
  tr '\134' '/' <<< "$out" | tr -d '\r' |
    { grep -E '\.rs:[0-9]+:[0-9]+: warning: (this function has too many|this block is too nested)' || [ $? -eq 1 ]; } | sort -u
  # WHY: clippy counts macro expansions, so one log line scores 8; rust-code-analysis reads the source
  out=$(scripts/cognitive.py 7 "${files[@]}") || { echo "ratchet: scripts/cognitive.py failed" >&2; return 1; }
  [ -z "$out" ] || tr '\134' '/' <<< "$out" | tr -d '\r'
}

over() { awk -v pat="$1" -v min="$2" 'index($0, pat) { split($NF, a, /[(\/)]/); if (a[2] + 0 > min) n++ } END { print n + 0 }'; }

measure() {
  local found
  found=$(lints) || return 1
  echo "functions-over-8-lines $(over 'too many lines' 8 <<< "$found")"
  echo "functions-over-3-parameters $(over 'too many arguments' 3 <<< "$found")"
  echo "functions-over-cognitive-7 $(grep -c 'cognitive complexity' <<< "$found" || [ $? -eq 1 ])"
  echo "functions-over-cognitive-15 $(over 'cognitive complexity' 15 <<< "$found")"
  echo "blocks-nested-over-2 $(grep -c 'too nested' <<< "$found" || [ $? -eq 1 ])"
  echo "files-over-200-lines $(wc -l "${files[@]}" | awk '$2 != "total" && $1 > 200' | wc -l)"
  echo "lint-expectations $(cat "${files[@]}" | grep -cE '#!?\[expect\(|^ +expect\(' || [ $? -eq 1 ])"
}

[ "${1:-}" = "--list" ] && { lints || exit 1; exit 0; }
now=$(measure) || exit 1
if [ "${1:-}" = "--lower" ]; then
  [ -f "$baseline" ] || cp /dev/null "$baseline"
  join -a 2 <(sort "$baseline") <(sort <<< "$now") | awk '$3 > $2 { print $1 " rose to " $3 "; fix it before lowering"; bad = 1 } END { exit bad }'
  printf '%s\n' "$now" | sort > "$baseline"
  exit 0
fi
join -a 1 -a 2 -e none -o 0,1.2,2.2 <(sort "$baseline") <(sort <<< "$now") | awk '
  $2 == "none" || $3 == "none" { print $1 ": measured or in the baseline, not both"; bad = 1; next }
  $3 > $2 { print $1 ": " $3 ", up from " $2 "; bring it back down"; bad = 1 }
  $3 < $2 { print $1 ": " $3 ", down from " $2 "; run scripts/check/ratchet.sh --lower to lock it in"; bad = 1 }
  END { exit bad }'
