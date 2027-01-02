#!/usr/bin/env bash
# usage: source scripts/lib.sh (tracked lists files git sees that exist; need fails when a tool is missing; default_base names the default branch; as_owner runs git as the repo owner; fetched downloads a file once and checks its hash; exported names a path for later steps)
set -euo pipefail
for bin in .tools/bin .tools/Scripts quality/node/node_modules/.bin "$HOME/go/bin"; do
  case $bin in /*) ;; *) bin="$PWD/$bin" ;; esac
  [ ! -d "$bin" ] || PATH="$bin:$PATH"
done
# WHY: elan is the fallback for lake and lean, so a lake already on PATH comes first
[ ! -d "$HOME/.elan/bin" ] || PATH="$PATH:$HOME/.elan/bin"
tracked() {
  local f
  while IFS= read -r f; do
    if [ -e "$f" ]; then printf '%s\n' "$f"; fi
  done < <(git ls-files --cached --others --exclude-standard -- "$@")
}
need() {
  local tool
  for tool in "$@"; do
    command -v "$tool" > /dev/null || { echo "$tool is missing: scripts/setup.sh installs it"; exit 1; }
  done
}
default_base() {
  local ref
  for ref in origin/HEAD origin/main origin/master "$(git rev-parse --abbrev-ref --symbolic-full-name '@{upstream}' 2> /dev/null)"; do
    if [ -n "$ref" ] && git rev-parse --verify --quiet "$ref^{commit}" > /dev/null; then
      echo "$ref"
      return
    fi
  done
  echo 0000000000000000000000000000000000000000
}
as_owner() {
  local ref owner
  ref=$(default_base)
  case $ref in *[!0]*) ;; *) ref=HEAD ;; esac
  owner=$(git log -1 --format='%an%x09%ae' "$ref" 2> /dev/null) || { echo "no commit to take the owner from: make the first commit by hand"; exit 2; }
  git -c user.name="${owner%%$'\t'*}" -c user.email="${owner#*$'\t'}" "$@"
}
crates_at_least() {
  [ -f quality/levels.txt ] || return 0
  awk -v least="$1" 'NF == 2 && $2 ~ /^L[0-4]$/ && substr($2, 2) + 0 >= least { print $1 }' quality/levels.txt
}
crate_dir() {
  scripts/workspace.py crates | awk -F'\t' -v c="$1" '$1 == c { print $2 }'
}
fetched() {
  local folder="$1" name="$2" url="$3" sha="$4"
  shift 4
  mkdir -p "$folder"
  if ! (cd "$folder" && echo "$sha  $name" | sha256sum --check --status 2> /dev/null); then
    curl --fail --location --retry 8 --retry-all-errors --silent --show-error "$@" \
      --output "$folder/$name" "$url"
    (cd "$folder" && echo "$sha  $name" | sha256sum --check)
  fi
}
exported() {
  local path
  # WHY: Git Bash's pwd -W gives C:/..., a path Rust can open on Windows
  path="$(pwd -W 2> /dev/null || pwd)/$2"
  if [ -n "${GITHUB_ENV:-}" ]; then
    echo "$1=$path" >> "$GITHUB_ENV"
  else
    echo "export $1=$path"
  fi
}
