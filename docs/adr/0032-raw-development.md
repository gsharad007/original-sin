# 0032: Developing DNG raw files

Status: accepted

## Context

Raw files have so far shown through the JPEG the camera embedded in them.
That JPEG is often small (a phone's DNG may carry one of a few hundred
pixels) and is the camera's own rendering, so a raw photo
looked no better than the JPEG beside it. Lightroom, darktable, digiKam
and Apple Photos develop raw files from what the sensor recorded.

The libraries that read raw files are LibRaw (C, LGPL or CDDL), rawloader
and rawler (Rust, LGPL) and the `dng` crate (AGPL). The app's licence
policy (`deny.toml`) allows none of them. DNG is an open format: phones
(Apple ProRAW, Google, Samsung) and many cameras (Leica, Pentax, Ricoh,
Hasselblad) write it, and Adobe's free DNG Converter turns any camera's
raw files into it.

## Decision

- DNGs are developed in Rust, in the `sin-raw` crate, which needs only
  `image` and `rayon`. Other raw files still show their embedded JPEG
  (since ADR 0042, Canon's CR2, Nikon's NEF and Sony's ARW are developed
  too, their colours fitted to that JPEG).
- The file is read as TIFF with every offset and count checked against
  its length. No more than 64 directories are tried and no directory may
  hold more than 1024 tags, so a looping or hostile file ends quickly.
- The sensor data is found in the full-size directory (`NewSubFileType`
  0, colour-filter or linear raw). It may be stored as it is (8 or 16
  bits, or 9 to 15 bits packed) or as lossless JPEG (ITU T.81 process
  14, all seven predictors, restart intervals in whole rows), in strips
  or tiles. A file that claims more samples than its data could hold is
  refused before memory is set aside for them, and so is a sensor of over
  200 megapixels.
- Each sample goes through the linearisation table, less its black
  level (with its repeating pattern), over the white level, inside the
  active area. A 2 by 2 colour filter in any order, and linear raw with
  three colours a pixel, are read.
- White balance is the camera's as shot (`AsShotNeutral`). Colour comes
  from the camera's matrix for daylight where it has one (otherwise its
  last), turned into sRGB as dcraw does: the matrix from sRGB to camera
  colours is scaled so white stays white and inverted. The camera's
  baseline exposure is applied, then the sRGB curve and a gentle S for
  a camera's contrast.
- Missing colours are filled in by Malvar, He and Cutler's interpolation.
  A picture wanted at no more than half the sensor's size across is made
  from each 2 by 2 block instead, which is about four times quicker.
- The default crop and the orientation are applied.
- Thumbnails come from the embedded JPEG where it is at least as big as
  the thumbnail, which is quick. The viewer, editing, faces, text, judging, printing and export
  use the developed picture, so what is edited is what is exported. When
  a DNG cannot be developed, its embedded JPEG is shown as before.

## Consequences

- Measured on four cores, release build, with a Canon 5D Mark II raw
  file (21 megapixels) turned into DNG by PiDNG: developed whole in 1.2 s
  stored as it is, 1.3 s as lossless JPEG in 256-pixel tiles (as Adobe's
  converter writes it, decoded side by side) and 1.8 s as one lossless
  JPEG; at half size 0.4, 0.55 and 1.1 s. The viewer asks for 3840
  pixels, so a sensor narrower than 7680 pixels is developed whole.
- Against LibRaw on the same file the picture matched closely (luminance
  correlation 0.994, the same colour cast), a little brighter from the
  tone curve. Small made-up DNGs written by PiDNG are kept as tests: red,
  grey and blue develop to (167, 64, 53), (175, 175, 175) and (50, 74,
  167) here and to (151, 54, 44), (160, 160, 161) and (39, 65, 152) in
  LibRaw. No DNG from a phone, a camera or Adobe's converter was tried.
- The DNG fuzz target found, on its first run, a tag type that sent
  reading a number round in a loop until the stack overflowed; it is
  fixed and kept as a seed.
- Not read, so shown through the embedded JPEG: lossy DNG, DNGs
  compressed with deflate or JPEG XL (newer ProRAW), floating-point
  data, colour filters that do not repeat every 2 by 2 pixels (Fujifilm
  X-Trans) and four-colour filters.
- Not applied: the forward matrices, camera calibration, profile hue and
  saturation maps and looks, so colours differ somewhat from Adobe's;
  black level deltas per row and column; the opcode lists, so a phone's
  lens shading (vignetting) and lens distortion corrections are missing;
  default scale for non-square pixels; and highlight recovery: light
  past what the sensor holds is clipped to white.
- The developed picture was 8-bit, like every other photo, until ADR
  0041: it is now 16-bit, and edits keep its depth.
