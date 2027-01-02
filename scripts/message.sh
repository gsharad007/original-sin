#!/usr/bin/env bash
# usage: scripts/message.sh subject|body|merge < text (subject: one line of at most 72 opening with an -ing word; body and merge: one line of at most 120)
set -euo pipefail
kind=${1:-}
case $kind in
  subject) max=72 ;;
  body | merge) max=120 ;;
  *) echo "usage: scripts/message.sh subject|body|merge < text"; exit 2 ;;
esac
text=$(cat)
bad=0
attribution='claude|anthropic|chatgpt|openai|copilot|gemini|co-authored-by|generated (with|by)|assisted-by|session_[0-9a-z]+|\bLLM\b|\bAI\b'
if grep -niE "$attribution" <<< "$text"; then echo "tool attribution above"; bad=1; fi
if grep -nP '[^\x09\x20-\x7e]' <<< "$text"; then echo "non-printable or non-ASCII text above"; bad=1; fi
if grep -nE '[[:blank:]]$' <<< "$text"; then echo "trailing whitespace above"; bad=1; fi
lines=$(grep -c . <<< "$text" || [ $? -eq 1 ])
longest=$(awk '{ if (length > n) n = length } END { print n + 0 }' <<< "$text")
if [ "$lines" -ne 1 ] || [ "$longest" -gt "$max" ]; then
  echo "$kind must be one line of at most $max characters (has $lines lines, longest $longest)"; bad=1
fi
if [ "$kind" = subject ]; then
  first=${text%%[[:space:]]*}
  not_doing='^(Bring|Thing|String|Spring|Swing|Sting|Cling|Fling|Sling|Wring|Nothing|Something|Anything|Everything|During|Morning|Evening|Ceiling)$'
  if ! [[ $first =~ ^[[:upper:]][[:lower:]-]*[[:lower:]]ing$ ]] || [[ $first =~ $not_doing ]]; then
    echo "subject must open with what the change is doing, one capitalised word ending in -ing such as Adding, Fixing or Updating (opens with: $first)"; bad=1
  fi
fi
exit $bad
