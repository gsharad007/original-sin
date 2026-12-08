#!/usr/bin/env bash
# Fetches the models for the tests that need them, checks each against the
# hash it was published with, and points the tests at them. The app
# downloads the same files, from the same pinned commit, on first use.
set -euo pipefail

zoo="https://media.githubusercontent.com/media/opencv/opencv_zoo/48b10fa505aeb51fbd127fc60a5c660040e823b7/models"
folder="test-models"
# A path Rust can open on Windows too: Git Bash's pwd -W gives C:/... there.
root="$(pwd -W 2>/dev/null || pwd)"

fetch() {
  local variable="$1" path="$2" sha="$3"
  local name="${path##*/}"
  mkdir -p "$folder"
  if ! (cd "$folder" && echo "$sha  $name" | sha256sum --check --status 2>/dev/null); then
    curl --fail --location --retry 5 --retry-all-errors --silent --show-error \
      --output "$folder/$name" "$zoo/$path"
    (cd "$folder" && echo "$sha  $name" | sha256sum --check)
  fi
  echo "$variable=$root/$folder/$name" >> "$GITHUB_ENV"
}

fetch SIN_FACE_MODEL face_recognition_sface/face_recognition_sface_2021dec.onnx \
  0ba9fbfa01b5270c96627c4ef784da859931e02f04419c829e83484087c34e79
fetch SIN_THINGS_MODEL image_classification_ppresnet/image_classification_ppresnet50_2022jan.onnx \
  ad5486b0de6c2171ea4d28c734c2fb7c5f64fcdbd97180a0ef515cf4b766a405
