# 0013: What photos show is named on this computer, kept in the cache and searched like tags

Status: accepted

## Context

Google Photos made "search for dog, beach, birthday cake" the expected way
to find a photo, and Picasa's successors and digiKam followed with
on-device labelling. People search what a photo shows far more often than
they tag it, so a library with no tags is otherwise unsearchable except by
date and place.

This app sends no photo anywhere, so the naming must run here, offline once
the model is downloaded, on Windows and Linux with no C library and no GPU.

## Decision

- **The model is PP-ResNet50** (Apache-2.0), an ImageNet classifier from
  the OpenCV model zoo, run by tract in Rust as the face models are. It
  was measured against MobileNetV2 from the same zoo: MobileNetV2 is 14 MB
  and about 25 ms a photo but right first time 69% of the time; PP-ResNet50
  is 103 MB and about 160 ms a photo on one core, right first time 82% of
  the time. Quality won: the naming runs once per photo, in the background,
  on every core.
- The model is **downloaded on first use** from a commit pinned in the
  OpenCV zoo, and kept only if its size and SHA-256 match the published
  file, as the face model is (`docs/adr/0011-faces.md`). Tools › Find what
  photos show says the size before it starts.
- It looks at the **cached 256-pixel thumbnail** (a video's frame when
  ffmpeg is installed): the shorter side scaled to 256, the middle 224
  square cropped, normalised with the ImageNet mean and spread.
- ImageNet's 1000 classes are too fine and too odd to show as they are
  ("Bell cote", "maillot"), and its fine dog breeds split one dog across
  several. So a photo keeps **each class the model gives at least 30%**,
  under a plainer name where the ImageNet one misleads, plus **about 85
  everyday words** (dog, cat, bird, car, boat, building, beach, mountain,
  food, fruit, sport, music, clothes, ...) whose classes together reach
  40%. A photo can show "dog" with no breed sure enough to name.
- What is seen goes in **`things.tsv` in the cache folder**, keyed by the
  photo's content, never into sidecars: the words are guesses, other
  programs would show them as the user's own tags, and a better model later
  should replace them without touching a file. Moved, renamed and copied
  photos keep their words; photos named before are skipped.
- The words are searched like tags: plain search words match them, and
  `thing:dog` (or `shows:dog`) matches a whole word. A **Things** section
  in the sidebar lists every word with its count, and the info panel says
  what a photo shows.

## Consequences

- "beach", "dog" and "car" find photos nobody tagged, on a computer with no
  network once the model is here.
- The words are ImageNet's: it has 120 dog breeds but no "person", "baby",
  "birthday" or "sunset", so people are found through faces and events
  through dates. A photo the model is unsure of gets no words.
- A first pass over a large library takes time: about 160 ms a photo on
  each core, plus making any thumbnail not yet cached. Cancel keeps nothing
  from the pass; the next one starts over on the photos not yet named.
- The cache can be deleted at any time; the next pass names everything
  again.
