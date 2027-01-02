#!/usr/bin/env bash
# usage: scripts/install-hooks.sh (points git at .githooks: the staged files' checks before a commit, hygiene and the changed crates' tests before a push)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
git config core.hooksPath .githooks
echo "hooks on: $(git config core.hooksPath)"
