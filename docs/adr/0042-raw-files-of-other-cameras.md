# 0042: Canon, Nikon and Sony raw files developed, their colours fitted to the camera's JPEG

Status: accepted

## Context

DNGs are developed from their sensor data (ADR 0032). Canon's CR2,
Nikon's NEF and Sony's ARW, the raw files most cameras write, showed
only the JPEG preview the camera put inside them: 8 bits, and as small as
1936 pixels across on older Canons.

Reading their sensor data is the easy half. Their colours are the hard
half: a DNG carries the camera's colour matrix, but these formats carry
none, so every raw developer keeps a table of matrices, one per camera
model. The open tables come from dcraw and Adobe's DNG Converter, by way
of LibRaw (LGPL or CDDL), rawloader and rawler (LGPL) and RawTherapee
and darktable (GPL). None is under a licence `deny.toml` allows, and
there is no permissive source of them. The decoders are the same: LibRaw,
rawloader and rawler are LGPL, and the `dng` crate is AGPL.

Every one of these files does carry the camera's own rendering: the JPEG
preview, made from the same exposure by the camera's own processing.

## Decision

- `sin-raw` reads the sensor data of:
  - CR2 (Canon, 2005 onwards): lossless JPEG in the fourth directory, its
    rows cut into slices side by side; the maker note's sensor
    information says which part saw light. The small raw sizes (sRAW,
    mRAW), which hold YCbCr, are refused.
  - NEF (Nikon): stored as it is, or compressed by Nikon's own scheme
    with its six fixed Huffman tables, lossless or lossy, through the
    curve in the maker note. Nikon's newer high-efficiency raw is not
    read.
  - ARW (Sony): stored as it is (12 or 14 bits), the older compressed
    kind (a byte a reading, through the camera's tone curve, to 12 bits)
    and the newer lossless JPEG in tiles. The first ARWs, packed by an
    earlier scheme, are refused.

  All of it is written here in Rust; nothing is linked to or copied from
  those decoders. Nikon's Huffman tables are values every reader of the
  format must use. Each offset and count is checked against the file
  as for DNG, and a sensor of over 200 megapixels is refused.
- Black levels come from the file where it gives them: the covered
  columns at the left of a Canon sensor, the black level in a Nikon maker
  note, Sony's black level tags. Otherwise a guess is made (nought, or
  Sony's usual 512 at 14 bits) and the fit below corrects it. The white
  level is the full scale of the data's bits, unless a pile of readings
  sits lower at the top of a colour's histogram, which is where the
  sensor filled.
- The colours are fitted to the camera's JPEG. Its picture is read at no
  more than 768 pixels across, turned into sRGB by its profile or, for
  Adobe RGB, by what its Exif says, not turned upright, with the JPEG's real size, which says
  how much of the sensor it shows: all of it when its size is within 3%
  of the sensor's, else the middle of it in the JPEG's shape.
  - The picture and the sensor are cut into the same grid of patches, at
    most 96 across. A patch counts less as its pixels vary (edges, where
    a little misplacement matters most) and not at all when the JPEG is
    nearly black or white there or the sensor near full in it.
  - A 3 by 3 matrix from the camera's colours to linear light, and a
    rising tone curve of 24 points spaced by stops, are fitted in turn,
    eight times: the matrix by weighted least squares pulled gently
    towards a typical camera's matrix with this photo's white balance, so
    that a photo of few colours still gets sensible ones; the curve as
    the JPEG's average level in each band of light.
  - Where the black level was guessed, the matrix gains an offset, from
    which a better black level is worked out, up to six times until it
    moves less than one level.
  - The matrix holds the white balance: the camera's colours of white
    are what it turns into white. It is split into that balance, which
    goes into demosaicing as a DNG's does, and the rest, which turns
    balanced colours into sRGB. The curve becomes the tone table, so the
    picture comes out at 16 bits as a DNG does.
  - The fit is refused, and the preview shown as before, when the
    patches miss the JPEG by more than 20 levels of 255 on average, or
    when their brightness goes with the JPEG's with a correlation under
    0.9: a turned, mismatched or flat preview. In a prototype of the fit,
    the patches of the real files below, shuffled, missed by 50 to 94
    levels with correlations near nought, and in place by 3 to 13 with
    correlations of 0.99 and more.
- The picture is cropped to what the JPEG shows, demosaiced as a DNG is,
  at half size when the picture wanted is no more than half the sensor
  across, and turned upright by the file's orientation.
- A lossless JPEG inside a raw file is the sensor data, not a preview.
  The largest JPEG in a raw file was taken as its preview, so a CR2 from
  an older Canon showed nothing (the sensor data is the largest JPEG in
  it, and no JPEG decoder reads lossless JPEG). Lossless frames are now
  passed over when looking for the preview.

## Consequences

- Three real raw files were tried, against what the camera's own JPEG
  shows (both shrunk to 300 pixels across):

  | Camera | JPEG | Mean miss | RMS miss | Luminance correlation |
  |---|---|---|---|---|
  | Canon 400D, CR2 | 1936 by 1288 | 1.4 levels | 1.9 | 0.9997 |
  | Canon 5D Mark II, CR2 | 5616 by 3744 | 4.9 | 6.9 | 0.993 |
  | Nikon D3S, NEF, lossless | 4256 by 2832 | 3.5 | 6.0 | 0.992 |

  The 5D Mark II file came from before the camera's release, and its JPEG
  is of a different moment from its sensor data; it fits all the same.
  In the prototype, the white balances the fit found agreed with those
  LibRaw reads from the files' maker notes, and its matrices were close
  to LibRaw's for these cameras. LibRaw (through rawpy) was used only to
  check, on this machine; it is not part of the app.
- Timed on four cores, release build, from the file to the picture: the
  400D whole (10 megapixels) in 0.82 s, at the viewer's 1200 pixels in
  0.42 s; the 5D Mark II (21 megapixels) in 1.8 s and 1.1 s; the D3S (12
  megapixels) in 0.89 s and 0.50 s.
- What the camera's JPEG does, the developed picture does: its white
  balance, contrast and colours, which is what the photographer saw on
  the camera. Its noise reduction and sharpening are not copied, and
  the 16 bits leave room to edit. A NEF of an aurora came out a little
  less green and a little more purple in the faint clouds than its JPEG.
- The files tested in CI are made-up ones of a scene with known colours,
  written in each kind read here, Huffman and Sony's blocks included;
  each develops within 8 levels of its JPEG. No real lossy NEF and no
  real ARW of any kind was tried, so those decoders are checked only
  against their descriptions.
- A fuzz target develops any bytes as a raw file, a made-up CR2, NEF and
  ARW among its seeds. Four minutes of it, 12,500 runs, found nothing.
- Not read, so shown through the embedded JPEG: CR3, RAF (Fujifilm),
  ORF (Olympus), RW2 (Panasonic), PEF (Pentax), small raw sizes, Nikon's
  high-efficiency raw, and any file whose preview is missing, turned or
  too unlike the sensor data to fit.
