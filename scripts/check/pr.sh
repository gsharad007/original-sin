#!/usr/bin/env bash
# usage: scripts/check/pr.sh (fails on a PR title or body in PR_TITLE and PR_BODY that is not one brief line, or a title not opening with an -ing word; skips when PR_TITLE is empty or PR_AUTHOR is Dependabot)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
if [ -z "${PR_TITLE:-}" ]; then echo "skip: not a pull request"; exit 0; fi
if [ "${PR_AUTHOR:-}" = 'dependabot[bot]' ]; then echo "skip: Dependabot writes its own title and body"; exit 0; fi
bad=0
printf '%s' "$PR_TITLE" | scripts/message.sh subject || { echo "PR title above breaks the commit subject rule"; bad=1; }
printf '%s' "${PR_BODY:-}" | tr -d '\r' | scripts/message.sh body || { echo "PR body above: write it as one brief line"; bad=1; }
exit $bad
