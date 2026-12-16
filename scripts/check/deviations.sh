#!/usr/bin/env bash
# usage: scripts/check/deviations.sh (fails on a record in quality/deviations.txt that is incomplete, expired or approved by a non-owner, or a config exception with no record)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
scripts/deviations.py
