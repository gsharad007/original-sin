#!/usr/bin/env bash
# usage: scripts/check/prose.sh
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
rulebooks=(':!scripts/check/prose.sh' ':!scripts/check/commits.sh' ':!scripts/clean-history.sh' ':!scripts/wipe-history.sh' ':!docs/coding-standards.md' ':!docs/coding-standards-cpp.md' ':!scripts/message.sh' ':!quality/planted.txt')
bad=0
crlf=$(git ls-files --eol | awk '$1 ~ /crlf|mixed/ || $2 ~ /crlf|mixed/ { print $NF }')
[ -z "$crlf" ] || { echo "$crlf"; echo "CRLF line endings above: convert them to LF"; bad=1; }
if git grep -nIiP '(?<![./\w])(claude|anthropic|chatgpt|openai|copilot|llm)(?!\w|\.md)' -- . "${rulebooks[@]}"; then
  echo "tool names above: leave them out of code, docs and paths"; bad=1
fi
filler='\b(delve|in conclusion|let.s dive|comprehensive suite|seamlessly|in today.s fast-paced|i hope this helps|we.re excited|the key insight|crucially|notably|importantly|surprisingly|it.s (important|worth) (to note|noting))\b'
if git grep -nIiE "$filler" -- . "${rulebooks[@]}"; then
  echo "filler phrases above: state the fact, or cut the sentence"; bad=1
fi
exit $bad
