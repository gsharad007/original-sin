#!/usr/bin/env bash
# usage: scripts/release-tag.sh X.Y.Z (tags the released version on origin/main once its checks pass, and pushes the tag so that CI publishes it)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
version="${1:?usage: scripts/release-tag.sh X.Y.Z}"
[[ "$version" =~ ^[0-9]+\.[0-9]+\.[0-9]+$ ]] || { echo "not X.Y.Z: $version"; exit 1; }
need gh
git fetch -q --tags origin main
! git rev-parse --verify --quiet "refs/tags/v$version" > /dev/null || { echo "v$version exists: pick the next version"; exit 1; }
commit=$(git rev-parse origin/main)
manifest=$(git show "$commit:Cargo.toml")
grep -qxF "version = \"$version\"" <<< "$manifest" || { echo "Cargo.toml on main is not at $version"; exit 1; }
changelog=$(git show "$commit:CHANGELOG.md")
grep -qF "## [$version] - " <<< "$changelog" || { echo "CHANGELOG.md on main has no section for $version"; exit 1; }
checks=$(gh api "repos/{owner}/{repo}/commits/$commit/check-runs?per_page=100" \
  --jq '.check_runs[] | select(.app.slug == "github-actions") | "\(.name) \(.status) \(.conclusion)"')
[ -n "$checks" ] || { echo "no CI run on $commit yet"; exit 1; }
if grep -vE ' completed (success|skipped|neutral)$' <<< "$checks"; then
  echo "the checks above on main have not passed"; exit 1
fi
as_owner tag -a "v$version" -m "Releasing $version" "$commit"
git push origin "v$version"
echo "pushed v$version; follow it with: gh run list --workflow release"
