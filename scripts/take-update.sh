#!/usr/bin/env bash
# usage: scripts/take-update.sh [--unattended] [pr-number...] (lands each Dependabot pull request, or every open one, as the owner's commit if the full checks pass)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
unattended=no
if [ "${1:-}" = --unattended ]; then unattended=yes; shift; fi
[ -z "$(git status --porcelain --untracked-files=no)" ] || { echo "the working tree has changes: commit or stash them first"; exit 2; }
if [ $# -gt 0 ]; then
  prs=("$@")
else
  mapfile -t prs < <(gh api 'repos/{owner}/{repo}/pulls?state=open&per_page=100' --jq '.[] | select(.user.login == "dependabot[bot]") | .number')
fi
mkdir -p target
start=$(git rev-parse HEAD)
: > target/taken.txt
: > target/updates.txt
report() {
  echo "$1" | tee -a target/updates.txt
  if [ -n "${GITHUB_ACTIONS:-}" ] && [[ $1 == left* ]]; then echo "::warning::$1"; fi
}
take() {
  local n=$1 before patch subject failed
  local files=()
  before=$(git rev-parse HEAD)
  patch=target/update-$n.diff
  [[ $n =~ ^[0-9]+$ ]] || { report "left $n: not a pull request number"; return; }
  [ "$(gh api "repos/{owner}/{repo}/pulls/$n" --jq '.user.login')" = "dependabot[bot]" ] || { report "left #$n: not by Dependabot"; return; }
  subject=$(gh api "repos/{owner}/{repo}/pulls/$n/commits" --jq 'last.commit.message' | scripts/dependabot.py message) || { report "left #$n: $subject"; return; }
  gh api "repos/{owner}/{repo}/pulls/$n" -H 'Accept: application/vnd.github.diff' > "$patch"
  mapfile -t files < <(git apply --numstat "$patch" | cut -f3)
  if [ "$unattended" = yes ] && ! printf '%s\n' "${files[@]}" | scripts/dependabot.py paths; then
    report "left #$n: it changes files an unattended update may not; take it by hand"; return
  fi
  git apply --index "$patch" || { report "left #$n: it does not apply on top of the updates before it"; return; }
  if printf '%s\n' "${files[@]}" | grep -E '^quality/(requirements\.(in|txt)|overrides\.txt)$' >/dev/null; then
    files+=(quality/requirements.txt)
    scripts/lock-tools.sh || { git reset -q --hard "$before"; report "left #$n: its pins do not lock"; return; }
  fi
  if scripts/setup.sh > "target/update-$n.log" 2>&1 && scripts/commit.sh "$subject" "${files[@]}" >> "target/update-$n.log" 2>&1 &&
    scripts/verify.sh full "$start" >> "target/update-$n.log" 2>&1; then
    echo "$n" >> target/taken.txt
    report "taken #$n: $subject"
    return
  fi
  failed=$(grep '^== ' "target/update-$n.log" | tail -1)
  git reset -q --hard "$before"
  scripts/setup.sh > /dev/null
  if [ -n "${GITHUB_ACTIONS:-}" ]; then echo "::group::target/update-$n.log"; tail -n 80 "target/update-$n.log"; echo "::endgroup::"; fi
  report "left #$n: checks fail at ${failed:-setup or commit} (target/update-$n.log)"
}
for n in "${prs[@]}"; do take "$n"; done
[ -s target/updates.txt ] || echo "no open Dependabot pull request"
handoff=
if [ "$unattended" = yes ] && [ -s target/taken.txt ]; then
  handoff=$(git format-patch --stdout "$start..HEAD" | gzip -9n | base64 -w0)
  [ ${#handoff} -le 100000 ] || { echo "the updates are too big to hand to the landing job: take them by hand"; exit 1; }
fi
if [ -n "${GITHUB_OUTPUT:-}" ]; then
  printf 'base=%s\ntree=%s\ntaken=%s\npatch=%s\n' "$start" "$(git rev-parse 'HEAD^{tree}')" "$(paste -sd' ' target/taken.txt)" "$handoff" >> "$GITHUB_OUTPUT"
fi
if [ -n "${GITHUB_STEP_SUMMARY:-}" ]; then cat target/updates.txt >> "$GITHUB_STEP_SUMMARY"; fi
if [ "$unattended" = no ] && [ -s target/taken.txt ]; then echo "next: scripts/push.sh; Dependabot closes each pull request once the default branch has its update"; fi
