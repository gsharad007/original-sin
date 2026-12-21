#!/usr/bin/env bash
# usage: scripts/check/pins.sh (fails when quality/requirements.txt is not what scripts/lock-tools.sh makes of quality/requirements.in, or a pin has no hash)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
now=$(mktemp -d)
trap 'rm -rf "$now"' EXIT
cp quality/requirements.txt "$now/requirements.txt"
scripts/lock-tools.sh "$now/requirements.txt"
if ! diff -u --label quality/requirements.txt --label now quality/requirements.txt "$now/requirements.txt"; then
  echo "quality/requirements.txt is out of step with quality/requirements.in: run scripts/lock-tools.sh and commit both"
  exit 1
fi
unhashed=$(awk '/^[A-Za-z0-9]/ && !/\\$/' quality/requirements.txt)
[ -z "$unhashed" ] || { echo "$unhashed"; echo "pins above have no hash: run scripts/lock-tools.sh"; exit 1; }
