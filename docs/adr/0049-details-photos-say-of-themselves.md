# 0049: The stars, tags and captions photos hold are read

Status: accepted

## Context

What the user says about a photo goes in an XMP sidecar (ADR 0006), and
since ADR 0039 it can also be written into JPEG and PNG photos. Nothing
read the other way: stars, keywords, captions and people that Lightroom,
Windows Photos, Picasa, Photoshop or a phone had written into the photos
themselves were ignored. Someone bringing a tagged collection lost that
work, and it is the first thing they would notice.

Those details live in three places. The XMP packet is written by
Lightroom, Windows Vista and later, digiKam and most programs since; the
IPTC record by Picasa, Photoshop and older programs; and Windows XP added
its own EXIF tags for stars, keywords, comments, titles and authors.
Cameras also carry the owner's name and copyright in EXIF, when set.

The scan already holds each photo's bytes while hashing it (photos up to
256 MiB), and keeps what it learns in the scan cache.

## Decision

- The scan reads what each photo says of itself while its bytes are in
  hand, and the scan cache keeps it beside the date, camera and place. No
  file is read again for it. The cache's version goes from 3 to 4: videos
  scanned before keep their records, and photos are read once more, the
  first time the library opens after the update, for what they say.
- The packet is believed first. The IPTC record, then Windows' EXIF
  tags, fill in what it leaves unsaid: stars, a reject, the colour label,
  keywords (all of them, once each whatever their case), the caption (the
  description, else the title), people with their face areas (the
  Metadata Working Group's regions, and Windows Photo Gallery's), the
  creator and the copyright. Turns, dates, places and edits are not taken
  from the packet: the file gives the date and place itself, and edits are
  ADR 0050's. Credits that are stand-ins ("unknown", "Copyright") are
  dropped.
- In a JPEG only the header before the picture is searched, so a second
  picture inside it, such as a phone's HDR gain map, does not count. A
  TIFF-based file (TIFF, DNG, CR2, NEF, ARW) keeps its packet in tag 700.
  Other kinds (PNG, WebP, HEIC, AVIF, CR3) are searched whole for their
  first packet. IPTC is read from a JPEG's Photoshop segment and a TIFF's
  tag 33723; it is UTF-8 when the record says so or reads as such, and
  Latin-1 otherwise.
- A photo with no sidecar starts with what it says. Once it has a sidecar,
  the sidecar is the record, as before: changes made in the app go there,
  and what the photo says no longer counts. Taking off the last thing a
  photo said writes a sidecar that says nothing, so it stays off.
- Finding a JPEG's EXIF now reads its header only. The EXIF library read a
  JPEG without EXIF to its end, copying it as it went.

## Consequences

- A collection tagged in Lightroom, Windows or Picasa opens with its
  stars, tags, captions and named people, which search, the sidebar and
  export then treat like the user's own.
- Measured in a release build on the real files on hand: a 3.4 MB JPEG
  without EXIF took 2.4 ms to look into and now takes 0.3 µs; JPEG
  portraits with EXIF take 3 to 16 µs; a 26 MB Canon CR2 takes 4 ms,
  nearly all of it the EXIF library copying the file, as before. None of
  the real photos on hand (four portraits, three raw files, two HEIC
  photos, an AVIF and an ExifTool sample DNG) said anything, and none was
  given anything; the DNG's "unknown" artist was the stand-in that showed
  stand-ins must be dropped.
- Photos edited in another program after the app wrote a sidecar are
  not read again for what they say: the sidecar stays the record, as
  ADR 0039 says.
- The first open after the update reads every photo again, once: as long
  as the first scan of the library took, less the videos.
- No file written by Lightroom, Windows, Picasa or a phone was on hand:
  the packets, records and tags in the tests were made to their
  specifications. IPTC records with extended lengths, compressed PNG
  packets and packets split across JPEG segments (extended XMP, whose
  main packet still comes first) are skipped.
