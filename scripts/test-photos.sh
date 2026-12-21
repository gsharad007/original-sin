#!/usr/bin/env bash
# usage: scripts/test-photos.sh (fetches the photos of people the tests use from the private original-sin-data repo into test-photos, checks each hash, and names the folder in GITHUB_ENV, or prints the export; skips without ORIGINAL_SIN_DATA_TOKEN)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
# shellcheck source=scripts/lib.sh
source scripts/lib.sh
token=${ORIGINAL_SIN_DATA_TOKEN:-}
[ -n "$token" ] || { echo "skip: no ORIGINAL_SIN_DATA_TOKEN, so the tests that look at photos of people have nothing to check"; exit 0; }
folder="test-photos"
photos="https://api.github.com/repos/gsharad007/original-sin-data/contents/test-photos"
while read -r name sha; do
  fetched "$folder" "$name" "$photos/$name" "$sha" \
    --header "Authorization: Bearer $token" --header "Accept: application/vnd.github.raw+json"
done << 'EOF'
astronaut.jpg b21d820553047b8f8ff7adaf597cba646cd6965967174c8419017787d3cb7b7a
pair.jpg 7e09e01b08e509d3a728c52e2aa35623c7654bb200a3e3ed9a64cbfd8f7cbce8
portrait-a.jpg 835f38063459fc26620fc3531968665424bbe5345ef6e568be030cf4a5a6af01
portrait-b.jpg 4608738a34a7d60816b07b8074f25f38937b6308a9c931dbd1e7924681c845b7
sign.jpg 52889992260780a60721029f7501aad371afba19e5fa47bd7321632d1e0f20bf
EOF
exported SIN_TEST_PHOTOS "$folder"
