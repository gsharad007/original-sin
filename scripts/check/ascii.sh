#!/usr/bin/env bash
# usage: scripts/check/ascii.sh (fails on bytes outside printable ASCII, tab and LF)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
if git grep -nIP '[^\x09\x0a\x20-\x7e]' -- . ':!vendor'; then
  echo "non-printable or non-ASCII bytes above: straight quotes, -, ..., plain words; escapes in test data"
  exit 1
fi
