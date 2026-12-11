# 0051: Details are written into WebP, TIFF, HEIC and AVIF photos too

Status: accepted

## Context

ADR 0039 let the user write details into JPEG and PNG photos, and kept
every other kind in sidecars. Phones now save HEIC (iPhones) or, more and
more, AVIF and WebP; scanners and editors save TIFF. Those photos kept
their stars and tags in sidecars only, which Windows, Google Photos and
phones do not read, and copies exported in those formats carried none.

Each kind has its own place for the XMP packet: WebP an `XMP ` chunk named
in the flags of a `VP8X` chunk; TIFF tag 700 of the first directory; HEIC
and AVIF, which are both HEIF files, an item of the `meta` box with the
type `application/rdf+xml`, placed by the `iloc` box and tied to the
picture by a `cdsc` reference.

## Decision

- The switch and the once-only button of ADR 0039 now also write into
  WebP, TIFF, HEIC, HEIF and AVIF photos. Raw files, DNG included, and
  videos still keep their details in sidecars: their makers' programs do
  not expect others to write into them. The writer refuses any other kind
  by its extension, whatever its bytes.
- **WebP**: the packet chunk is replaced where it was, or put after the
  picture and its Exif chunk. A simple file gains a `VP8X` chunk, its
  size and see-through flag read from the picture's own header.
- **TIFF**: nothing in the file moves. A packet that fits where the old
  one was is written there; otherwise the old one is blanked and the new
  one goes at the end. A file with no packet gets a copy of its first
  directory at the end with the tag added, and its header points there.
  Both byte orders are written; BigTIFF is not.
- **HEIC and AVIF**: a packet that fits where the old one was is written
  there. Otherwise it goes in a new `mdat` box at the end; the `meta` box
  gains the item, its `infe` entry and its reference when new, and every
  place in `iloc` after the `meta` box moves by as much as it grew. Files
  with anything but `ftyp`, `meta`, `mdat`, `free` and `skip` boxes at the
  top, such as image sequences, whose `moov` box holds places of its own,
  are refused, as are items running to the end of the file.
- Packets written into TIFF, HEIC and AVIF files keep 2 KB of spaces
  before their end marker, as the XMP specification suggests, so the next
  change usually fits where the packet is and the file does not grow.
- Each new file is checked before it is used. WebP: every chunk but the
  header and the packet the same and in order, and the header the same
  but its packet flag. TIFF: every byte of the old file the same but the
  header's pointer, the packet's entry and the old packet, and every
  other entry the same. HEIC and AVIF: every item but the packet holding
  the same bytes, every other box the same, and the old references kept.
  The packet must read back in every case.
- Copies exported as WebP, TIFF or AVIF carry their creator, copyright,
  caption, tags, stars and date as JPEG and PNG copies do (ADR 0034).

## Consequences

- HEIC photos from iPhones, AVIF and WebP photos from phones and the web,
  and TIFF scans carry their stars, tags and captions to programs that do
  not read sidecars.
- ExifTool's `-validate` passes on written WebP (lossy and lossless),
  HEIC and AVIF files, and reads the stars, caption and tags from them
  and from TIFF files. libheif decodes the written HEIC and AVIF photos to
  the same pixels as before and finds the packet; Pillow and ImageMagick
  open the written WebP and TIFF files, with the same pixels.
- Random changes to written and unwritten files of every kind never make
  the writer fail badly, and whatever it writes it then finds already
  says what it was told.
- No file straight from a phone or a camera was on hand: the HEIC files
  tried were made by libheif and the AVIF files by libavif. An iPhone's
  HEIC holds more items (a depth map, a gain map, thumbnails), each of
  which is checked to keep its bytes.
- A TIFF or HEIF packet that outgrows its room leaves its old place
  blank, so the file grows by the new packet; it then has room again.
