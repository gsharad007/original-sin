# 0034: Creator, copyright, and the details copies carry

Status: accepted

## Context

Lightroom, digiKam, Bridge and Photo Mechanic let a photographer say who
took a photo and who owns it. They also save that pair as a metadata
template (a "preset"), to stamp on a whole shoot at once. Picasa wrote
captions and tags into exported copies, so they showed up on websites and
in other apps.

Until now the app kept these details in sidecars only (ADR 0006). Copies
went out bare: a JPEG exported, put in a web gallery or uploaded to Drive
(ADR 0033) lost its caption, tags, stars and date, and had no way to carry
a copyright.

## Decision

- A photo has a creator and a copyright, typed under "Creator and
  copyright" in the info panel and set on the chosen photos with Enter,
  like tags. They go in the sidecar as `dc:creator` (an ordered list:
  several names typed apart by `;`) and `dc:rights` (the default
  language). `xmpRights:Marked` is set to `True` whenever a copyright is
  given. Each of these is read back from sidecars written by other tools.
- The pair can be saved under a name, and the saved names appear as
  buttons that set both at once on the chosen photos, as one step to undo.
  Templates are app settings kept with the others, not part of a library,
  so they follow the user from library to library.
- Copies made for others (exports, web galleries' large photos and Drive
  uploads) carry an XMP packet. It holds the creator, copyright, caption,
  tags, stars, colour label and the time taken. JPEG copies keep it in an
  `APP1` segment after any JFIF segment, and PNG copies in an `iTXt` chunk
  (`XML:com.adobe.xmp`) after the header, where Windows, Lightroom,
  digiKam, exiftool and the web read them. Thumbnails stay bare.
- Export settings say what copies carry: details but not where the photo
  was taken (the default, because a copy may go anywhere), details and the
  place, or nothing.
- Nothing only this app reads goes in a copy: no pick or reject, no
  favourite, no edits and no face areas, which a crop would put in the
  wrong place. An "Original file" copy is the original's bytes untouched,
  as before.
- WebP, AVIF and TIFF copies carry nothing yet; each keeps metadata its own
  way, and the encoders used have no place for it.

## Consequences

- exiftool reads every field from both JPEG and PNG copies, and its
  `-validate` finds nothing wrong; Pillow opens both and finds the packet.
  The PNG chunk's check value is computed from the standard and tested
  against known values.
- A packet larger than one JPEG segment (64 KB) is left out rather than
  split, since few readers join extended XMP. It would take thousands of
  tags to reach that.
- The copyright is text, not a legal notice the app checks; the field
  only says what the user typed.
- Copies now carry the time they were taken, which a gallery's page
  already showed. The place stays out unless asked for.
