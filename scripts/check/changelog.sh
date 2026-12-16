#!/usr/bin/env bash
# usage: scripts/check/changelog.sh (fails when CHANGELOG.md is not Keep a Changelog form with Unreleased first, or a release tag has no section)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
scripts/changelog.py check
