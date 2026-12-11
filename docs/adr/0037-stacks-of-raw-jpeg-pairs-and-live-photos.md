# 0037: RAW+JPEG pairs and Live Photos are shown as one photo

Status: accepted; Live Photos are paired by their identifier first since
ADR 0053

## Context

A camera set to RAW+JPEG writes two files for every press of the shutter,
and an iPhone's Live Photo is a HEIC or JPEG with a few seconds of MOV
beside it. Shown as they are, a day of shooting fills the grid twice over,
and starring, tagging, moving or binning one file leaves its other half
behind. Lightroom, Picasa's successors, Apple Photos and digiKam all keep
such files together.

## Decision

- The catalog finds stacks whenever it is built or changed: files in the
  same folder with the same name, ignoring case, that differ only in their
  extension. A stack has one cover, a JPEG or HEIC (`.jpg`, `.jpeg`,
  `.heic`, `.heif`, `.hif`), and partners: camera raw files (`.dng`,
  `.cr2`, `.cr3`, `.nef`, `.arw`, `.orf`, `.rw2`, `.raf`, `.pef`) and a
  Live Photo's video (`.mov` or `.mp4` of at most 50 MB).
- No stack is made where it would be a guess: two covers with one name
  (a JPEG and a HEIC), a partner taken more than a day from its cover (a
  camera counter that went round), a video too large to be a Live Photo,
  or anything else, such as a PNG.
- The grid shows the cover only, marked RAW, LIVE or RAW+LIVE. A partner
  shown without its cover, when a search finds only the video, stays. The
  details panel names the files stacked with the photo.
- What is said of a photo reaches its whole stack: stars, flags, colour
  labels, favourites, tags, captions, places, creator and copyright, date
  fixes, places from a GPS track, keeping the best of a burst, albums,
  moving, renaming (partners take the cover's new name with their own
  extension) and binning. Quarter turns reach the raw file but not the
  video, which has its own turn. Edits to the picture, and faces, stay on
  the file they were made on, because a raw file and its JPEG are drawn
  differently. All of a step undoes at once.
- The viewer has a button for each file of the stack: the JPEG, the raw
  file, and Live, which plays the video in place. Stepping, comparing,
  slideshows and closing go on from the cover.
- "Stack pairs" beside the photo count turns stacking off and on; the
  choice is kept between runs. Off, every file is shown and handled on
  its own.
- Bursts are not stacked. Each photo of a burst is a different picture,
  so they stay in the grid, gathered under Bursts with the best marked
  (ADR 0031).

## Consequences

- A RAW+JPEG library shows as many photos as were taken, and every
  organising action keeps the pair together, on disk and in the catalog.
- Exports, prints, collages, shares and uploads use the cover, the photo
  shown. A raw file is exported by showing stacks apart first.
- A raw file renamed or moved by another program without its JPEG is no
  longer stacked and shows on its own.
- Counts in the grid are of photos shown, so they fall when stacking is
  on.
- Stacks are found in the catalog crate, tested on catalogs built in the
  tests: pairs and Live Photos, each reason for no stack, and hiding. The
  app's tests drive the edits, date shifts, viewer, moves, renames and
  binning through messages, and the toggle, viewer buttons and details
  line through the accessibility tree.
