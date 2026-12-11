# 0053: Live Photos are paired by the identifier both halves carry

Status: accepted

## Context

ADR 0037 stacks a Live Photo's picture and video when they share a folder
and a name. Names are a weak sign. A Takeout or an import that meets a
name twice renames one file (`IMG_0001 (1).MOV`), so the halves fall
apart; and any short video named like a photo beside it, from another
phone or another day's counter, was stacked with it.

Apple writes one identifier, a UUID, into both halves: in the picture's
Exif maker note (`Apple iOS`, tag `0x0011`, which ExifTool calls
ContentIdentifier) and in the video's metadata
(`com.apple.quicktime.content.identifier`). Apple Photos shows two files
as one Live Photo only when both carry the same one.

## Decision

- The probe reads the identifier from the maker note of a JPEG or HEIC
  as it already reads the Exif, and from the video's `moov` box as it
  already reads Apple's keys. Nothing more is read from disk. The maker
  note is read in either byte order, and only a well-formed UUID counts.
- Facts carry it as sixteen bytes (`LiveId`), and the scan cache keeps
  it, as version 6. An older cache keeps only its videos too long to be
  a Live Photo's (over 50 MB), which are the slow ones to read again;
  photos and short videos are read once more, so the identifiers are
  found without reading a large library again in full.
- Stacks are found in two passes over the catalog, each grouping by a
  hash map in one pass. First the files of one folder sharing an
  identifier: a single cover and its videos are stacked whatever their
  names. Then, as before, the files sharing a name, leaving out those
  already stacked and any video whose identifier differs from its
  would-be cover's. A file with no identifier, such as a raw file or a
  video an editor rewrote without Apple's keys, still stacks by name.
- Two covers with one identifier, an original and an edited copy saved
  beside it, make no stack by identifier; a cover sharing the video's
  name still takes it by name.

## Consequences

- A Live Photo stays one photo when its halves were renamed apart, and a
  stranger's video named like a photo is no longer stacked with it.
- Pairing stays within a folder, so moving and renaming a stack keep
  their meaning; halves in two folders are shown apart.
- The identifier is read from what is already in memory: the cost is a
  scan of a maker note's directory, a few dozen entries.
- Tested on maker notes built in the tests in both byte orders, which
  ExifTool reads as the same ContentIdentifier; on broken and foreign
  notes; through the Exif of a JPEG; on a HEIC fixture, the library's
  own test picture to which ExifTool copied such a note; on a MOV the
  real ffmpeg wrote with Apple's key; end to end through the index and
  its cache; on cache versions 3, 4 and 5; and on catalogs built in the
  tests: halves named apart, identifiers that differ, one half without
  one, two covers with one identifier, and other folders. Not on files
  from a real iPhone.
