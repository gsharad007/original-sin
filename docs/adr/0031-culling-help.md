# 0031: Help choosing which photos to keep

Status: accepted

## Context

A day out leaves hundreds of photos: runs of near-identical shots, some
shaken or out of focus, some with a blink. Lightroom, Aftershoot, Apple
Photos and Google Photos help pick the keepers by spotting blur, shut
eyes and bursts. Copies and look-alikes (ADR 0013) find repeats but not
which repeat is better. The app promises that no photo leaves the
computer, and nothing here needs to: the face finder ships with the app.

## Decision

- Tools › Find blurry photos, shut eyes and bursts judges every photo
  not judged before, in the background with progress and a Stop button.
  It downloads nothing. What it finds is kept by content hash in
  `quality.tsv` in the app's cache, never in sidecars: it is the
  computer's judgement, not the user's. Videos are not judged.
- Sharpness is measured on the photo at no more than 1024 pixels across,
  so the photo's own size does not change it. The picture is split into
  8 by 8 parts, and in each the strength of the Laplacian (each pixel
  against the four beside it) is averaged. The photo's sharpness is that
  of the second sharpest part, so a sharp subject on a soft background is
  sharp, while one part of noise or a hot pixel does not make a photo
  sharp. At 12 or less it looks blurry. Sharp test photos measure 41 to
  99, the same photos blurred by one pixel 11 to 27, and by two 5 to 7.
- Faces are found with YuNet, as in ADR 0011, at 1600 pixels. Each eye
  is cut out level and scaled so the eyes are 100 pixels apart; its
  darkest pixels are found from its own light and dark. An open eye
  shows a block of at least 8 rows that are a quarter or more dark (the
  iris and pupil: 9 to 13 in the test portraits); a shut eye shows only
  the thin line of lashes (3 to 6). A face's eyes count as shut only if
  both look shut, so a wink or an eye in shadow is not a blink. Faces
  whose eyes are less than 24 pixels apart, or too flat to tell, are not
  judged.
- A burst is two or more photos from the same camera, each taken no more
  than 2 seconds after the one before. The best of a burst has no shut
  eyes, then the most detail; with nothing judged, the first.
- The sidebar lists Blurry, Eyes shut and Bursts once anything is found.
  Bursts keeps each run together, oldest first, with its best marked
  Best. Keep the best of each burst, beside the photo count and on the
  Bursts row's menu, rejects every other photo of each burst, leaving
  those already picked or rejected, and can be undone. `is:blurry` and
  `is:blinking` search, and the info panel says when a photo looks
  blurry or someone's eyes look shut.

## Consequences

- Judging a 12-megapixel JPEG takes about an eighth of a second on one
  core, measured, decoding included; 50,000 photos are about 14 minutes
  on eight cores.
- These are hints for review, not verdicts. Intended blur (motion, soft
  focus, fog) reads as blurry, and very dark or flat photos may too.
  Shut eyes are judged from the lashes and iris, so dark glasses, deep
  shadow, faces turned away and small faces are skipped or read as
  open; a narrowed smile may read as shut. Nothing is rejected or
  deleted unless asked.
- Bursts are found by time and camera, not by look, so two different
  scenes shot within two seconds are one burst. Phones that record whole
  seconds only put a fast burst in one second, which still groups.
