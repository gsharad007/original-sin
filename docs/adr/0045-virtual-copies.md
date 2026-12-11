# 0045: Virtual copies: more than one set of edits for one file

Status: accepted

## Context

A photo had one set of edits, kept in its sidecar. To try a black and
white version beside the colour one, or a square crop beside the full
frame, the user had to duplicate the file, which doubles the disk it
takes and splits its stars and tags. Lightroom's virtual copies and
darktable's duplicates give one file several sets of edits, each shown
as a photo of its own.

## Decision

- A virtual copy is a second entry in the catalog for the same file. It
  shares what was read from the file (its date, camera, place and
  content) and has its own stars, flags, tags, caption and edits. Each
  entry carries a copy number: 0 for the photo itself, 1 and up for its
  copies. A copy is named after its photo: `IMG_1.JPG (copy 2)`.
- A copy keeps all it is in a sidecar of its own beside the photo,
  `IMG_1.JPG.copy2.xmp`, written in the same way as the photo's own and
  written even when it says nothing, as the file is what keeps the copy.
  On opening, each folder of the library is read once for such sidecars;
  one whose photo is gone is passed over.
- "Make virtual copy" (the grid's Edits menu, the edit panel, Ctrl+') makes
  a copy of each chosen photo or copy, with its edits as they are, numbered
  after its file's other copies, and shows it: in the viewer, the first
  copy made. Its edits are saved to its own sidecar from then on.
- Moving and renaming act on files: a copy chosen moves its photo, each
  file once, and every copy's sidecar goes with the photo under its new
  name. Binning a photo bins its copies' sidecars too. Binning only
  copies ("Remove virtual copy…", "Remove this copy…" in the edit panel,
  or Delete) asks first and bins only their sidecars, through the
  system's trash; the photo stays. Copies chosen with photos stay.
- Work that reads files does it once a file: finding faces, things and
  writing, judging sharpness, learning descriptions and making thumbnails
  ahead skip copies, and what was found is shown on the copies too. A
  copy is never a duplicate of its photo, never part of its burst, and
  never stacked with a raw file or Live Photo video.
- Exporting names a copy apart, so `{name}` gives `IMG_1 (copy 2)`.
  Details are never written into a file for a copy, even with write-back
  on, as the file is its photo's.

## Consequences

- One file can carry as many looks as wanted, at the cost of a small
  sidecar each.
- Albums and faces belong to the file: a copy is in every album its photo
  is in, and adding a copy to an album adds its photo too. Faces named in
  a group are named on the photo, not its copies.
- Positions held elsewhere stay right: a new copy is added at the end, and
  removing copies starts undo afresh, as binning photos does.
- Other programs see the copies' sidecars as stray files: darktable names
  its duplicates differently, and Lightroom keeps virtual copies in its
  catalog alone, so neither reads these.
