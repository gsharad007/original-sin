#!/usr/bin/env bash
# usage: scripts/models.sh (fetches the models the tests use into test-models, checks each hash, and names them in GITHUB_ENV, or prints the exports)
set -euo pipefail
cd "$(git rev-parse --show-toplevel)"
zoo="https://media.githubusercontent.com/media/opencv/opencv_zoo/48b10fa505aeb51fbd127fc60a5c660040e823b7/models"
clip="https://github.com/mlfoundations/open_clip/releases/download/v0.2-weights"
vocabulary="https://raw.githubusercontent.com/mlfoundations/open_clip/v2.24.0/src/open_clip"
folder="test-models"
# WHY: Git Bash's pwd -W gives C:/..., a path Rust can open on Windows
root="$(pwd -W 2> /dev/null || pwd)"
fetch() {
  local variable="$1" url="$2" sha="$3"
  local name="${url##*/}"
  mkdir -p "$folder"
  if ! (cd "$folder" && echo "$sha  $name" | sha256sum --check --status 2> /dev/null); then
    curl --fail --location --retry 5 --retry-all-errors --silent --show-error \
      --output "$folder/$name" "$url"
    (cd "$folder" && echo "$sha  $name" | sha256sum --check)
  fi
  if [ -n "${GITHUB_ENV:-}" ]; then
    echo "$variable=$root/$folder/$name" >> "$GITHUB_ENV"
  else
    echo "export $variable=$root/$folder/$name"
  fi
}
fetch SIN_FACE_MODEL "$zoo"/face_recognition_sface/face_recognition_sface_2021dec.onnx \
  0ba9fbfa01b5270c96627c4ef784da859931e02f04419c829e83484087c34e79
fetch SIN_THINGS_MODEL "$zoo"/image_classification_ppresnet/image_classification_ppresnet50_2022jan.onnx \
  ad5486b0de6c2171ea4d28c734c2fb7c5f64fcdbd97180a0ef515cf4b766a405
fetch SIN_CLIP_MODEL "$clip"/vit_b_32-quickgelu-laion400m_e32-46683a32.pt \
  46683a32721d5c68911153698992361285d20ca690bb4f317c11e45c03d798fa
fetch SIN_CLIP_VOCABULARY "$vocabulary"/bpe_simple_vocab_16e6.txt.gz \
  924691ac288e54409236115652ad4aa250f48203de50a9e4722a6ecd48d6804a
fetch SIN_TEXT_FINDER "$zoo"/text_detection_ppocr/text_detection_en_ppocrv3_2023may.onnx \
  03f550c6b406fda8bf54bd8327815f6c7e2edd98cea02348c93d879254366587
fetch SIN_TEXT_READER "$zoo"/text_recognition_crnn/text_recognition_CRNN_EN_2021sep.onnx \
  a84b1f6e11a65c2d733cb0cc1f014aae3f99051e3f11447dc282faa678eee544
