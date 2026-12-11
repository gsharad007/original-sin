# 0040: AVIF is decoded in Rust, by rav1d without assembly

Status: accepted; the file is read item by item without avif-parse, and
grids, animated files, the clean aperture and high dynamic range are
handled, since ADR 0056

## Context

AVIF, the AV1 picture in a HEIF file, is what Chrome, Android, Netflix's
and many web tools save, and what this app's own export makes. Until now
the app did not even list `.avif` files, and said AVIF showed a
placeholder (ADR 0010). The HEIC decoders read HEVC only.

The usual decoders are dav1d and libaom, both C. Linking C would need a
C toolchain and its libraries on every build machine, which the app has
avoided so far. In Rust there are:

- **rav1d** 1.1 (BSD-2-Clause), a port of dav1d. It offers only dav1d's C
  interface, so using it needs `unsafe` code, which this workspace forbids.
  Its default build includes dav1d's assembly, which needs the `nasm`
  assembler on x86.
- **avif-decode** 3 (BSD-3-Clause), which wraps rav1d 1.1 safely. It
  needs Rust 1.98, three versions past this workspace's minimum, and turns
  on rav1d's assembly on x86, so every build machine would need `nasm`.
- **re_rav1d** 0.1.3 (BSD-2-Clause), Rerun's build of rav1d from 2024. It
  adds a safe interface copied from dav1d-rs, its assembly can be left
  out, and it needs Rust 1.79.
- **zenavif** and **rav1d-safe**, which are AGPL and so ruled out.

## Decision

- A new crate, `sin-avif`, decodes AVIF with `avif-parse` (MPL-2.0) for
  the file and `re_rav1d` for the picture, built without assembly. It is a
  crate of its own, as `sin-raw` is for DNG, so it can be fuzzed alone.
- `avif-parse` gives the AV1 data of the primary picture and of its alpha.
  The rest the app reads itself from the file's boxes, in a small walker:
  the colour description (`colr` `nclx`), an ICC profile (`colr` `prof`),
  the quarter turns (`irot`) and the mirror (`imir`) of the primary item,
  through `pitm`, `ipco` and `ipma`.
- The decoder's own accessors for colour primaries, transfer and matrix
  panic on values the standard reserves, which a broken file can hold, so
  they are never called. The matrix comes from `nclx`; without one BT.601
  is used, as libavif does. The range comes from the decoded picture.
- YUV is turned into RGB here: BT.601, BT.709, BT.2020, FCC, SMPTE 240M
  and the identity matrix (GBR), in video or full levels, at 8, 10 or 12
  bits. Colour planes at half size are blended from the four nearest
  samples, each sited midway between the pixels it covers, as libavif's
  default does. Alpha is read from its own picture, and premultiplied
  colours are divided out. Pictures of more than 8 bits stay at 16 bits a
  channel.
- The turn is applied, then the mirror. libavif and the HEIF standard of
  2022 read `imir` axis 0 as swapping top and bottom, which a file Pillow
  saved with the Exif orientation 5 confirmed; that reading is used. The
  Exif orientation an AVIF file may carry is not applied again.
- An ICC profile wins; otherwise colour primaries and a transfer other
  than sRGB's are turned into sRGB through moxcms from their code points,
  as Display P3 is from its profile (ADR 0029).
- AVIF is checked before HEIC: AVIF files name HEIF's `mif1` brand too.
- `.avif` is listed as a photo, offered in the Linux and Windows "Open
  with" lists, and its Exif date, camera and place are read as HEIC's are.
- A picture over 2^28 pixels is refused before it is decoded, and the
  decoder is told the same limit.
- avif-parse sets memory aside by the sizes and counts a file gives, and
  copies each piece of an item the file locates, so before it reads a file
  the app checks that every box at the top, in `meta`, in `iprp` and in
  `ipco` fits in what holds it; that `iinf` and `iloc` have room for the
  entries they count; and that `iloc` places at most 4096 pieces adding up
  to at most four times the file. A piece of an item can take no bytes in
  `iloc` and run to the end of the file, so without this a file of a few
  kilobytes could have it copy itself millions of times. Fuzzing found the
  first of these, an `ftyp` box claiming exabytes.
- avif-parse checks its own state with a debug assertion where a release
  build returns an error, so it is built without debug assertions in
  development too, and its fuzz target is built as the app is.

## Consequences

- AVIF photos show, make thumbnails, export, take edits and are found by
  date, camera and place like other photos. The app's own AVIF exports
  read back.
- Building needs no assembler and no newer Rust. Without assembly the
  decoder is slower than dav1d: a noisy 12-megapixel AVIF of 3 MB took
  about half a second to decode on four cores in a release build, against
  70 ms for a JPEG of the same picture. A thumbnail is made from the whole
  picture, as for HEIC, since AV1 has no smaller picture inside.
- re_rav1d is a fork from 2024 and has not had rav1d's later fixes. If
  avif-decode or rav1d gains a safe interface usable at this workspace's
  Rust version without an assembler, it should replace it.
- re_rav1d leaks 48 bytes each time a decoded picture is dropped (its
  `dav1d_picture_unref` makes an empty picture whose shared parts are
  never freed). Making thumbnails for 100,000 AVIF photos leaks about
  5 MB. Its fuzz target does not look for leaks.
- Grid pictures (tiles put together, as some cameras and phones save
  large AVIFs), animated AVIFs, the clean aperture crop (`clap`) and HDR
  tone mapping are not handled: avif-parse refuses a grid and a file whose
  main brand is `avis`, which show a placeholder, and PQ or HLG pictures
  are turned into sRGB without tone mapping, so their highlights clip.
- libavif with libyuv weakens BT.709 blues a little at 8 bits; this
  decoder follows the matrix exactly, so such blues come out a few levels
  stronger than in programs built on libyuv.
