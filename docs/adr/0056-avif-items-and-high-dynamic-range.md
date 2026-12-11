# 0056: AVIF read item by item, and high dynamic range brought down

Status: accepted

## Context

ADR 0040 left four things out of AVIF: grids, animated files, the clean
aperture crop and tone mapping. avif-parse refuses a grid and any file
whose main brand is `avis`, so those showed a placeholder, and pictures
coded with the PQ or HLG transfer had every highlight clipped to white.
ADR 0054 did the same for HEIC.

- Grids (tiles put together into one picture) are how large AVIFs from
  libavif's `--grid`, some cameras and phones are stored.
- An animated AVIF holds a track of frames. libavif and ffmpeg both keep
  its first frame as an ordinary still picture too, the file's primary
  item, which readers that know no tracks can show; avif-parse turns such
  files away by their brand before it looks.
- PQ and HLG pictures come from Lightroom's HDR exports, from cameras that
  save HLG HEIF (Sony, Canon) and from HDR AVIF tools. The app draws on
  an ordinary sRGB screen (egui draws 8-bit sRGB), so their light has to
  be brought down to its range rather than cut off.
- Gain-map photos (Android's Ultra HDR JPEG, Apple's HEIC, ISO 21496-1
  in AVIF and HEIC) keep an ordinary picture, the base, and a gain map
  that turns it into a brighter one for HDR screens. For an ordinary
  screen the base is the picture to show. libavif makes the base the
  primary item and lists a tone-mapped item (`tmap`) beside it.

## Decision

- `sin-avif` reads the file's items itself: `pitm`, `iinf` (entry
  versions 2 and 3), `iloc` (versions 0 to 2, in the file or in `idat`),
  `iref` (16- and 32-bit ids) and `ipco`/`ipma`. avif-parse is dropped,
  and with it the one MPL-2.0 licence among the app's crates.
  Nothing is set aside by a count the file gives; boxes are walked as they
  come. The checks of ADR 0040 stay: items stored in more than 4096
  pieces, or pieces adding up to more than four times the file, are
  refused, now as `iloc` is read. Items in other files or made from other
  items' bytes (construction method 2) are not read. The decoder is never
  given empty data, which re_rav1d answers with an abort when built with
  debug assertions (fuzzing found it).
- A `grid` item is put together from the items it lists (`dimg`), row by
  row, by its `ImageGrid` description. Every tile must be an AV1 picture
  saying the same size (`ispe`), as many as the rows and columns, covering
  the grid's size, and holding no more than 2^28 pixels together, all
  checked before anything is decoded. Tiles decode on every core; each
  then gives its pixels to the whole through its own YUV reader, and the
  tiles at the right and bottom are cut to the grid's size. They must
  decode to the size they said, with one depth and one chroma layout. The
  grid's colour description is its own, else its first tile's. Its alpha,
  a grid of its own, is used when laid out like the colour.
- The clean aperture (`clap`) is cut first, then the turn, then the
  mirror, as HEIF orders them. It is used only when it falls on whole
  pixels within the picture, as libavif asks.
- An animated AVIF shows its first frame: its primary item when it has
  one. Without one, the first sample of the first AV1 track that is not
  an alpha track is read (`stco` or `co64`, `stsz`), with the colour
  description its sample entry gives.
- A gain-map photo shows its base. When the primary item is a `tmap`, the
  first item it is made from, the base, is shown. The gain map itself is
  not applied. JPEG and HEIC readers show the primary picture, which is
  already the base.
- Pictures whose code points say PQ (16) or HLG (18), from AVIF or HEIC,
  are brought down in `sin-library`'s colour step, as BT.2390 describes:
  - Light is worked out in nits: PQ's directly, HLG's as a display of
    1000 nits shows the scene (BT.2100's display gamma of 1.2 on the
    scene's light). A table of 65,536 entries does this per sample.
  - White paper is 203 nits (BT.2408) and stands for the screen's white.
  - The brightest light is what the file's `clli` says, else its
    mastering display's (`mdcv`), else 1000 nits; HLG's is the display's
    1000. heic-rs reads no light levels, so a HEIC's is 1000.
  - BT.2390's spline, in PQ's own steps, keeps light up to a knee below
    white paper and eases the rest into what is left, so the brightest
    comes to the screen's white. It is applied to each pixel's brightest
    channel and all three are scaled alike, so colours keep their hue.
  - The colours are then turned from the picture's primaries into sRGB's
    by the matrix of their colorants (moxcms's, Bradford-adapted to D50),
    and colours past sRGB are scaled back as a whole, not clipped channel
    by channel. Only primaries H.273 defines are taken.
  - The result is 16 bits a channel.

## Consequences

- A 3 × 2 grid of 64 × 64 tiles cut to 180 × 120 decodes within 2 levels
  of libavif 1.4, a 2 × 2 grid with an alpha grid within 1, the clean
  aperture within 1 of libavif's own picture cut the same way, and the
  first frame of animated AVIFs from Pillow 13 and ffmpeg 6.1 within 2 and
  3. Read from its track instead, the first frame is the same, byte for
  byte. The five fixtures of ADR 0040 decode byte for byte as they did
  through avif-parse.
- Tone mapping has no single right answer to test against; it is tested
  by what it must do. A grey ramp keeps every step distinct and comes to
  white at the brightest light, light under about 88 nits is left as it
  is (60 for a picture of 2000 nits), HLG's three-quarter signal lands where
  PQ's 203 nits does, a bright orange keeps its proportions, and BT.2020's
  green comes in whole. White paper shows at about 80 % of the screen's
  white light for a picture of 1000 nits, and 70 % for 2000: that is the
  room its highlights get. Pictures in it look a little darker than in
  programs that clip.
- Bringing 12 megapixels down took about half a second (0.52 s) on four
  cores in a release build, on top of decoding, which took 1.1 s for a
  12-megapixel AVIF of fine noise (9.7 MB).
- An HDR screen is not used: the app draws sRGB at 8 bits, so HDR photos
  show as an ordinary screen would show them.
- A gain map is not applied. A file whose base is HDR and whose gain map
  leads to an SDR picture shows the app's own tone mapping of the base,
  not the one its author made. Such files are rare: Android, Apple,
  Adobe's default and libavif's default all keep an SDR base.
- Animated AVIFs do not play. Turns a track's matrix may give, and alpha
  tracks, are not read for the first frame.
- Fuzzing found the decoder given empty data, which a debug build of
  re_rav1d aborts on; it is refused now. Ten minutes more on three
  processes (157,000 runs with debug assertions), and the whole corpus run
  once again, found nothing else, and no input slower than 0.7 s. What
  stops such runs now and then is re_rav1d's own debug check of its shared
  buffers, in its CDEF filter, when threads race: for a block at the
  picture's left edge it takes a slice from two pixels further left,
  which it does not read, while another thread writes them. Release
  builds do not check, and CI fuzzes without debug assertions.
