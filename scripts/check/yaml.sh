#!/usr/bin/env bash
# usage: scripts/check/yaml.sh (fails on a yamllint warning or error, with the settings in .yamllint.yml)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
mapfile -t files < <(tracked '*.yml' '*.yaml')
[ ${#files[@]} -gt 0 ] || { echo "skip: no YAML files"; exit 0; }
need yamllint
yamllint -s -c .yamllint.yml "${files[@]}"
