# 0026: Search by description, on this computer

Status: accepted

## Context

Searching by words finds only what was written down: file names, tags,
captions, people and the thousand names the photo naming model knows
(ADR 0013). People remember photos by what is in them, in their own
words: "kids on a beach at sunset", "the red car in the snow". Google
Photos and Apple Photos answer such searches with a model that puts
pictures and sentences in one space, where a photo and a sentence that
describes it land close together. This app promises that no photo leaves
the computer, so the model has to run here.

The model must be openly licensed, downloadable from a host the app
already trusts, small enough to run on a laptop processor, and readable
without running anything the file holds.

## Decision

- The model is OpenCLIP's ViT-B/32 trained on LAION-400M (MIT licence),
  from the `open_clip` project's own GitHub release, with CLIP's
  vocabulary from the same project at a release tag. Both are pinned by
  URL, size and SHA-256 and kept only if they match, like the face and
  naming models. Together they are 607 MB, downloaded the first time
  Tools › Learn to search by description runs.
- The checkpoint is an old-style PyTorch file: Python pickles followed
  by the raw numbers. The `sin-clip` crate reads it with its own small
  pickle reader. The reader knows the few instructions a checkpoint
  uses and rebuilds tensors and ordered dictionaries; any other call the
  file names is recorded as an unknown object and never made. Nothing in
  the file is run. Only the tensors asked for are read; the rest are
  skipped.
- The model runs in plain Rust on `ndarray`, without a machine learning
  runtime: the picture transformer for photos, the text transformer for
  descriptions, and CLIP's byte-pair tokenizer.
- Learn looks at each photo once, from its thumbnail, in batches of
  eight across all processor cores, as a background task with progress
  that can be stopped. It takes about an eighth of a second per photo per
  core. Each photo's point (512 numbers of length one) is kept as bytes
  with one scale, 548 bytes a photo with its content hash, in
  `points.bin` in the app's cache. Photos are known by content hash, so a
  moved or renamed photo is not looked at again, and running Learn again
  looks only at new photos.
- The ✨ Describe switch beside the search box reads the search's plain
  words as a description. Filters (`year:2023`, `rating>=3`, `#tag`,
  `-word`) still apply. The photos the filters pass are ranked by how
  alike their point is to the description's, best first, and those more
  than 0.07 below the best match are left out. Until the description's
  point is worked out, what was shown stays.
- The text half of the model is loaded in the background the first time
  a description is read while Describe is on, and let go when Describe is
  turned off. Only the newest description typed is read; earlier ones
  still waiting are dropped. The switch is remembered between runs.
- If the photos were never looked at, Describe says to run Learn first.
  If the model files are gone, the description is not read, Describe
  turns off and says why.

## Consequences

- The download is large, 607 MB, and is asked for only when Learn is
  chosen. The model and points live in the cache folder, so clearing it
  means downloading and looking again.
- Looking at a large library takes time: 50,000 photos are about 13
  minutes on eight cores. Reading a description takes well under a
  second once the text half is loaded.
- The cut-off of 0.07 below the best match is a fixed number, chosen on
  a small set of photos. On some searches it shows too many photos, on
  others too few. Sorting is by likeness only while Describe is on; the
  chosen order applies again when it is off.
- The model learnt from pictures and captions on the web. It knows
  common things and scenes well, and rare ones, small details and text
  in photos poorly. It can carry the biases of that data.
- The points stay in the cache and are never written to sidecars or
  photos.
- CI downloads the model too, so the tests that run the real model run
  on every push: of four descriptions, a photo of an astronaut is matched
  best with "an astronaut in a spacesuit" and a photo of two men in suits
  with "two men in suits", and the app's look, keep and read path is run
  end to end.
