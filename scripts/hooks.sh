#!/usr/bin/env bash
# usage: scripts/hooks.sh commit-msg <file> | pre-commit | pre-push [remote] | range <base> | pr (the instant checks of the repo it is run in: messages, identities and added lines; pre-push reads git's ref lines from stdin; quality/raw.txt names paths whose content is not read)
set -euo pipefail
kit=$(cd "$(dirname "$0")" && pwd)
cd "$(git rev-parse --show-toplevel)"
zeros=0000000000000000000000000000000000000000
tools='claude|anthropic|openai|copilot|\[bot\]'
signature='^[[:space:]]*co-authored-by:.*@|^claude-session:|generated (with|by) \[claude|claude\.ai/code/session_[0-9a-z]{10}|noreply@anthropic\.com'
dependabot='dependabot[bot] <49699333+dependabot[bot]@users.noreply.github.com>'

message() {
  "$kit/message.sh" "$1"
}

identity() {
  local who=$1
  [ "$who" != "$dependabot" ] || return 0
  if grep -qiE "$tools" <<< "$who"; then
    echo "$who: tool or bot identity: author and committer are the repo owner"; return 1
  fi
  if [ -f quality/authors.txt ] && ! grep -qxF -- "$who" quality/authors.txt; then
    echo "$who: not in quality/authors.txt"; return 1
  fi
}

added() {
  local out=(':(top)') line
  if [ -f quality/raw.txt ]; then
    while IFS= read -r line; do
      case $line in '' | '#'*) ;; *) out+=(":(top,exclude)$line") ;; esac
    done < quality/raw.txt
  fi
  git -c core.quotepath=false "$@" --no-color --no-ext-diff --no-renames --diff-filter=AM -U0 -- "${out[@]}" | LC_ALL=C awk '
    /^diff --git / { header = 1; next }
    header && /^\+\+\+ / { file = substr($0, 7); next }
    /^@@ / { header = 0; split($3, at, ","); line = substr(at[1], 2) + 0; next }
    !header && /^\+/ { print file ":" line ": " substr($0, 2); line++ }'
}

content() {
  local lines bad=0
  lines=$(added "$@")
  [ -n "$lines" ] || return 0
  scan() { LC_ALL=C grep "$@" <<< "$lines" | head -n 20; }
  if scan -P '[^\x09\x0d\x20-\x7e]'; then echo "non-ASCII or hidden characters above"; bad=1; fi
  if scan -P '^[^:]*:[0-9]+: .*[ \t]\r?$'; then echo "trailing whitespace above"; bad=1; fi
  if scan -E '^[^:]*:[0-9]+: (<{7}|>{7})( |$)'; then echo "merge conflict marker above"; bad=1; fi
  if scan -E '^[^:]*:[0-9]+: .*-----BEGIN [A-Z ]*PRIVATE KEY-----'; then echo "private key above"; bad=1; fi
  if cut -d' ' -f2- <<< "$lines" | grep -iE "$signature"; then echo "tool signature above"; bad=1; fi
  return $bad
}

commit() {
  local c=$1 author committer kind=subject bad=0
  author=$(git log -1 --format='%an <%ae>' "$c")
  [ "$author" != "$dependabot" ] || return 0
  committer=$(git log -1 --format='%cn <%ce>' "$c")
  identity "$author" || bad=1
  [ "$committer" = "$author" ] || identity "$committer" || bad=1
  if git rev-parse --verify --quiet "$c^2" > /dev/null && [[ $(git log -1 --format=%s "$c") == Merg* ]]; then
    kind=merge
  fi
  git log -1 --format=%B "$c" | message "$kind" || bad=1
  git rev-parse --verify --quiet "$c^2" > /dev/null || content show --format= "$c" || bad=1
  [ $bad -eq 0 ] || echo "commit $c breaks the rules above"
  return $bad
}

commit_msg() {
  local text kind=subject
  if [ "${GIT_EDITOR:-}" = : ]; then
    text=$(cat "$1")
  else
    text=$(sed '/^# -* >8 -*$/,$d' "$1" | git stripspace --strip-comments)
  fi
  if git rev-parse --verify --quiet MERGE_HEAD > /dev/null && [[ $text == Merg* ]]; then kind=merge; fi
  printf '%s' "$text" | message "$kind"
}

pre_commit() {
  local bad=0 role who
  for role in AUTHOR COMMITTER; do
    who=$(git var "GIT_${role}_IDENT")
    identity "${who% * *}" || bad=1
  done
  content diff --cached || bad=1
  return $bad
}

pre_push() {
  local remote=${1:-origin} ref sha there old c bad=0 known
  while read -r ref sha there old; do
    [ "$sha" != "$zeros" ] || continue
    case $there in
      refs/notes/*) echo "$ref: git notes carry metadata beside commits: do not push them"; bad=1 ;;
      refs/tags/*)
        if [ "$(git cat-file -t "$sha")" = tag ]; then
          git for-each-ref --format='%(contents)' "$there" | message merge || bad=1
        fi ;;
    esac
    known=()
    if [ "$old" != "$zeros" ] && git cat-file -e "$old^{commit}" 2> /dev/null; then known=("$old"); fi
    for c in $(git rev-list "$sha" --not --remotes="$remote" ${known[@]+"${known[@]}"}); do
      commit "$c" || bad=1
    done
  done
  return $bad
}

range() {
  local base=$1 c bad=0
  git rev-parse --verify --quiet "$base^{commit}" > /dev/null || { echo "base ref $base not found"; return 1; }
  for c in $(git rev-list "$base..HEAD"); do
    commit "$c" || bad=1
  done
  return $bad
}

case ${1:-} in
  commit-msg) commit_msg "$2" ;;
  pre-commit) pre_commit ;;
  pre-push) pre_push "${2:-origin}" ;;
  range) range "$2" ;;
  pr) "$kit/check/pr.sh" ;;
  *) echo "usage: scripts/hooks.sh commit-msg <file> | pre-commit | pre-push [remote] | range <base> | pr"; exit 2 ;;
esac
