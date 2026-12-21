#!/usr/bin/env bash
# usage: scripts/check/markdown.sh (fails on a markdownlint rule pymarkdown finds, with the settings in .pymarkdown.json)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
mapfile -t files < <(tracked '*.md')
[ ${#files[@]} -gt 0 ] || { echo "skip: no Markdown files"; exit 0; }
need pymarkdown
pymarkdown --config .pymarkdown.json scan "${files[@]}" || { echo "Markdown above: scripts/md_blanks.py --fix <file> adds missing blank lines"; exit 1; }
