#!/usr/bin/env bash
# usage: scripts/check/wiring.sh (fails on a check missing from verify.sh, CI or a skill, or a skill that types inline Python)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
bad=0
for script in scripts/check/*.sh; do
  name=$(basename "$script" .sh)
  [ "$name" = commits ] || grep -qE "^(fast|full|deep)=.*\b$name\b" scripts/verify.sh || { echo "$name: not in a group of scripts/verify.sh"; bad=1; }
  grep -q "scripts/check/$name.sh" .github/workflows/ci.yml || { echo "$name: not run by .github/workflows/ci.yml"; bad=1; }
  grep -qs "scripts/check/$name.sh" .claude/skills/*/SKILL.md || { echo "$name: no skill in .claude/skills names it"; bad=1; }
  head -2 "$script" | grep '^# .*usage: scripts/check/' >/dev/null || { echo "$script: second line must say what it fails on and its usage"; bad=1; }
done
inline='\bpython3? +(-[A-Za-z]+ +)*-c +["\x27]'
if grep -nP "$inline" .claude/skills/*/SKILL.md; then
  echo "inline Python above: move it to a script in scripts/ with parameters"; bad=1
fi
exit $bad
