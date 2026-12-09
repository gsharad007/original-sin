# 0006: What the user says about a photo lives in XMP sidecars

Status: accepted

## Context

A photo manager needs stars, flags, colour labels, tags, people, captions,
places, rotation and albums. The project's first rule is that originals are
never changed, so none of this can be written into the photo files. It also
has to outlive this tool: the user may move to Lightroom, digiKam or
darktable later, and may arrive from Picasa.

## Decision

- Per-photo metadata goes into an XMP sidecar next to the photo. An existing
  `IMG_1.JPG.xmp` or `IMG_1.xmp` is used; otherwise a new `IMG_1.JPG.xmp` is
  made. A photo with nothing to say gets no sidecar.
- Ratings and labels use `xmp:Rating` and `xmp:Label`, tags use `dc:subject`
  plus `lr:hierarchicalSubject` and `digiKam:TagsList`, captions
  `dc:description`, places `exif:GPSLatitude`/`GPSLongitude`, faces MWG
  regions, and the creator and copyright `dc:creator` and `dc:rights`
  (ADR 0034). Pick/reject and favourite go in our own namespace.
- Writing keeps everything else in the sidecar: only the properties we manage
  are replaced. A sidecar is written to a hidden partial file and renamed.
- Albums and saved searches belong to the library, not one photo, so they go
  in `<library>/.original-sin/albums.json`.
- Picasa's `.picasa.ini` files and its `contacts.xml` are read once, on
  request, and merged into the sidecars. They are never written.
- Rotation is metadata. Export applies it to the copy; the original keeps its
  bytes.

## Consequences

- Other tools see the stars, tags, places and faces without an export step.
- Copying or moving a photo outside the app loses its sidecar unless the
  sidecar moves too.
- Edits go through one writer thread in order, so two quick edits to the same
  photo cannot land out of order.
