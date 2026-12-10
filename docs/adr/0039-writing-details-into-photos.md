# 0039: Details can be written into JPEG and PNG photos, if the user asks

Status: accepted

## Context

What the user says about a photo goes in an XMP sidecar beside it (ADR
0006), and the photo itself is never written. Lightroom, digiKam and
darktable read those sidecars, but many programs do not: Windows Explorer,
Google Photos, phones, web galleries and most viewers only see what is
inside the file. People who share their photos, or keep them in more than
one program, want their stars, tags and captions to travel with them.
Picasa, Lightroom ("Automatically write changes into XMP") and digiKam all
offer to write into the file, and none of them does so by default.

Writing into a photo changes its bytes, so its hash. This app knows each
photo by the hash of its whole file: the thumbnail cache, the faces found,
what photos show, the points for search by description, the words read in
photos, the merge ledger and the look-alike hashes are all keyed by it.

## Decision

- A switch in Tools, "Details in files", writes into JPEG and PNG photos
  as well as their sidecars from then on. It is off by default and kept
  between runs, like other app settings. Beside it, "Write into the chosen
  photos now" writes the chosen photos once, whether the switch is on or
  not, which brings photos described before it was turned on up to date.
- Only JPEG and PNG are written. A JPEG keeps its XMP packet in an `APP1`
  segment and a PNG in an `iTXt` chunk, so both are written by walking the
  file's segments or chunks in this app's own code, with no new
  dependency. HEIC, WebP, TIFF, RAW and video keep their details in
  sidecars only.
- What goes in is what other programs understand: stars, colour label,
  tags, caption, people, place, date, creator and copyright. Edits and
  turns stay out: only this app draws an edit, and a turn would fight the
  camera's own orientation. A packet already in the file keeps everything
  else it held, such as a panorama's properties.
- The picture is never touched. A rewritten JPEG must hold the same bytes
  from its image data on, and a rewritten PNG the same other chunks in the
  same order, or nothing is written. A compressed XMP chunk, a broken
  file, a read-only file and a packet too big for a JPEG segment are
  refused, with a reason. A file whose packet already says the same is
  left alone.
- The new file is written beside the old one, given the old one's modified
  time (and on Windows its created time), flushed to disk and then renamed
  over it, so a crash leaves either the old file or the new one.
- Before the file is replaced, its new hash is noted against the hash the
  library first knew it by, in `rewritten.tsv` in the app's scan cache. A
  scan that finds the new hash reports the first one, so every cache keyed
  by content, and the merge ledger, still match the photo. A photo written
  twice still maps to its first hash.
- Writes go through the same writer thread as sidecars, after them, and are
  shown as the same save task. Failures do not stop the rest: the notice
  names the one photo that failed, or how many did and one of them.

## Consequences

- Stars, tags and captions are seen by programs that ignore sidecars, and
  travel with a photo that is copied, uploaded or shared.
- The sidecar stays the record. Details that other programs wrote into a
  photo are not read back, and a change made in another program is not
  seen unless it also writes the sidecar.
- A date set or shifted in this app goes in as XMP `exif:DateTimeOriginal`
  only. The EXIF date in the file is left as the camera wrote it, so a
  program that reads only EXIF still sees the old date.
- Writing rewrites the whole file, so writing into many large photos takes
  as long as copying them.
- Clearing the app's cache forgets which hashes were rewritten. Rewritten
  photos are then found again as new content: their thumbnails, faces and
  findings are worked out again, and the merge ledger may not recognise
  them.
- A backup or sync program sees each written photo as changed and copies it
  again.
- The segment and chunk rewriting, the refusals, the kept times, the hash
  note before the rename, the scan's first hash, the writer's notices, the
  switch, the once-only button and their menu are tested.
