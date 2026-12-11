# 0041: Edits are worked at 16 bits a channel

Status: accepted; 10-bit HEIC photos are decoded at 16 bits and deep photos go onto the
graphics card at their depth since ADR 0054

## Context

The CPU drew every edit on 8-bit pixels, and rounded to whole levels after
each step: after straightening, after the tone tables, after the colour
step, after each local adjustment and effect, and after sharpening. Each
rounding loses up to half a level, and a strong push spreads what is left,
so skies and shadows could band. Photos with more than 8 bits lost them
before the first edit:

- a DNG was developed to 8 bits (ADR 0032);
- 16-bit PNG and TIFF photos, and 10- and 12-bit AVIFs (ADR 0040), were
  narrowed when they were edited, and their copies were 8-bit.

The graphics card (ADR 0021) rounded where the CPU did, so that the two
agree.

## Decision

- The CPU works at 16 bits a channel from the first step to the last, for
  every photo, and rounds once, to 8 bits for the screen, thumbnails, prints,
  collages and galleries.
  - Each step reads a channel as a level from 0 to 255 with its fraction
    and writes it back at 16 bits, so the sums each step does are unchanged.
  - The tone tables have 65,536 entries a channel. The catalog works out
    the tone settings and the curve's line once, then reads them at every
    level, and builds one table when the three channels share one.
  - The colour step (saturation, warmth, the finish) works on levels with
    fractions.
- A DNG is developed to 16 bits: its tone table runs from linear light to
  65,536 levels, one step for each.
- A copy keeps 16 bits when the photo has more than 8 and the copy is PNG
  or TIFF; a watermark is drawn at that depth. JPEG, WebP and AVIF copies,
  and copies of 8-bit photos, are 8-bit. A copy with no see-through pixel
  loses its alpha channel at either depth.
- The card is sent the photo at 8 bits, as before, but no longer rounds
  between steps:
  - its tone tables are 32-bit floats, read between entries;
  - at full size it blends the four nearest pixels itself in full
    precision, since a sampler may blend 8-bit pixels at 8 bits;
  - it rounds once, at the end.

  It still matches the CPU within a mean of a quarter of a level at full
  size and within 1 level when shrunk, across the same nine recipes.
- An uncropped, level photo is no longer copied before its tone is worked
  out, and the picture as decoded is let go once it is reshaped.

## Consequences

- Strong edits on 8-bit photos are rounded once instead of six or more
  times. Deep photos keep their depth through the edits and into PNG and
  TIFF copies, so they can be edited again elsewhere.
- Timed on a 24-megapixel JPEG on four cores, with exposure, contrast,
  saturation and sharpening:
  - a redraw for the screen took 171 ms against 133 ms at 8 bits;
  - a full-size develop took 0.86 s against 0.71 s;
  - the most memory used went from 442 MB to 667 MB.

  Exports develop several photos at once, so exporting large photos at
  full size takes more memory than before.
- The card still has the photo at 8 bits, so a deep photo's preview drawn
  there is 8-bit underneath; the CPU's export of it is not.
- HEIC is decoded to 8 bits, so it gains only the single rounding. Raw
  files other than DNG are edited through their embedded 8-bit preview.
- Histograms and the automatic fixes still count 256 levels, each holding
  257 of the 16-bit ones.
