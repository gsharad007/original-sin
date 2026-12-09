# 0033: Sharing: more formats and web galleries

Status: accepted

## Context

Copies could be exported as JPEG or PNG, or as the original file. Other
photo managers also write WebP, AVIF and TIFF, and Picasa, digiKam,
Lightroom and FastStone make web galleries: a folder holding a page of
thumbnails that open large, to put on a website or hand over on a stick.

The `image` crate already writes WebP (without loss only), TIFF and, with
its `avif` feature, AVIF through `ravif` and `rav1e` (pure Rust, BSD).
Reading AVIF needs `dav1d`, a C library, which stays out (ADR 0010).

## Decision

- Export settings offer JPEG, AVIF, PNG, WebP without loss, TIFF without
  loss and the original file. A copy with no see-through pixels is
  written without an alpha channel, so it is no bigger than it needs to
  be. AVIF is made at quality 80 and the encoder's fastest speed.
- Tools › Make a web gallery asks for a folder and makes a new folder in
  it, named after the gallery's title (numbered if taken, never writing
  into a folder already there). In it go `index.html`, `photos/` with
  each photo developed, turned and watermarked at the export settings'
  size (2048 pixels if none is set) and `thumbs/` at 480 pixels, all
  JPEG at quality 88, made side by side.
- The page is one file with its own styles and script and nothing
  fetched from elsewhere, so it works opened from the disk, without
  internet, and on any web host. Thumbnails fill rows by their shapes
  and load as they scroll into view. A photo opens large with its
  caption and the day it was taken; the arrow keys, a swipe or the
  buttons move between photos, and Escape or a click closes it.
- The title is typed under Tools › Web gallery settings, or else taken
  from what is shown (the album, person, place, year or folder). Captions
  and titles are escaped, so a caption cannot add to the page.
- The gallery is background work like the rest (ADR 0020): counted, and
  stoppable, in which case the page shows the photos already made. The
  page opens in the browser when it is done. Videos are left out.

## Consequences

- Measured on four cores with a 2048-pixel photo: AVIF took 2.8 s and
  came out at 138 KB, a quarter of the 569 KB JPEG at quality 90; at
  speed 8 it took 9 s and was 10% smaller. AVIF is labelled as slow to
  make.
- WebP copies are lossless, so they are larger than JPEG; the `image`
  crate has no lossy WebP encoder.
- The app writes AVIF but still cannot show it, so AVIF copies look like
  placeholders if they are brought back into the library.
- `cargo deny` gained one narrow exception: `rav1e` names
  `libfuzzer-sys` (NCSA, a BSD-style licence) for its own fuzzing builds
  only, so it is never built into the app.
- The page was checked in Chromium: the grid, opening, moving with the
  arrow keys, closing with Escape, the caption and the escaping, with no
  script errors. It was not tried in Firefox or Safari, or on a phone.
