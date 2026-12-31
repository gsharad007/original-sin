#!/usr/bin/env bash
# usage: scripts/check/logging.sh
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
bad=0
macro='\b(trace|debug|info|warn|error)!\('
if git grep -nE "$macro\$" -- '*.rs' ':!vendor'; then
  echo "log statements above span lines: make each one line, or a log_ function"; bad=1
fi
if git grep -nE "map_err\(\|[a-z_]*\| ([a-z_]+::)*$macro" -- '*.rs' ':!vendor'; then
  echo "logging in map_err above: log with inspect_err on the call that failed"; bad=1
fi
if git grep -nE '^.{101,}$' -- '*.rs' ':!vendor' | grep -E "$macro"; then
  echo "log statements above are over 100 columns"; bad=1
fi
exit $bad
