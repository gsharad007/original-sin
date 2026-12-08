#!/usr/bin/env bash
# Fetches the face recognition model for the tests that need it, checks it
# against the hash it was published with, and points the tests at it. The
# app downloads the same file, from the same pinned commit, on first use.
set -euo pipefail

url="https://media.githubusercontent.com/media/opencv/opencv_zoo/48b10fa505aeb51fbd127fc60a5c660040e823b7/models/face_recognition_sface/face_recognition_sface_2021dec.onnx"
sha="0ba9fbfa01b5270c96627c4ef784da859931e02f04419c829e83484087c34e79"
name="face_recognition_sface_2021dec.onnx"

mkdir -p face-model
if ! (cd face-model && echo "$sha  $name" | sha256sum --check --status 2>/dev/null); then
  curl --fail --location --retry 5 --retry-all-errors --silent --show-error \
    --output "face-model/$name" "$url"
  (cd face-model && echo "$sha  $name" | sha256sum --check)
fi

# A path Rust can open on Windows too: Git Bash's pwd -W gives C:/... there.
root="$(pwd -W 2>/dev/null || pwd)"
echo "SIN_FACE_MODEL=$root/face-model/$name" >> "$GITHUB_ENV"
