#!/usr/bin/env bash
# usage: scripts/check/secrets.sh (fails on a secret gitleaks finds in history, the index, unstaged changes or untracked files)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
need gitleaks
bad=0
scan() { gitleaks "$@" --no-banner --redact --verbose --no-color --log-level warn || bad=1; }
scan git .
scan git --pre-commit --staged .
scan git --pre-commit .
while IFS= read -r f; do scan dir "$f"; done < <(git ls-files --others --exclude-standard)
[ "$bad" -eq 0 ] || echo "secrets above: revoke each one, then remove it from history with scripts/clean-history.sh"
exit $bad
