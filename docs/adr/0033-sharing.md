# 0033: Sharing: more formats, web galleries and Drive uploads

Status: accepted

## Context

Copies could be exported as JPEG or PNG, or as the original file. Other
photo managers also write WebP, AVIF and TIFF, and Picasa, digiKam,
Lightroom and FastStone make web galleries: a folder holding a page of
thumbnails that open large, to put on a website or hand over on a stick.
Picasa uploaded straight to its web albums; Google Photos has no way in for
other apps any more, but Google Drive does, and the app can already sign in
to Drive to import from it (ADR 0008).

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
- The title is typed under Tools › Sharing settings, or else taken
  from what is shown (the album, person, place, year or folder). Captions
  and titles are escaped, so a caption cannot add to the page.
- The gallery is background work like the rest (ADR 0020): counted, and
  stoppable, in which case the page shows the photos already made. The
  page opens in the browser when it is done. Videos are left out.
- Tools › Upload to Google Drive makes a new folder at the top of My
  Drive, named by the same title, and sends a copy of each chosen photo
  into it, made exactly as an export would be (format, size, watermark,
  names); with "Original file" the files go as they are, videos too. Each
  copy is made in memory and sent with Drive's multipart upload, one file
  a request, an original file read from disk as it goes. Drive's MD5 of
  what it received must match ours, or the file is counted as failed. A
  dropped connection or a busy server (429 or 5xx) is tried again after 2
  and then 4 seconds; other refusals are not.
- The sign-in is the one the Import tab keeps, with the user's own OAuth
  client. It now asks for two scopes at once: reading Drive, as before,
  and `drive.file`, which lets the app add files and change only those it
  added. If Drive has not been signed in to yet, the upload opens the
  browser to sign in first; if no client has been added, it says where to
  add one. A sign-in made without leave to add files is told to sign in
  again.
- The upload is background work too: counted, stoppable between files,
  and it opens the new folder in the browser when it is done.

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
- An upload sends each file whole. A very large video sent over a slow
  link starts again from the beginning if it fails, and a request that
  fails after Drive has kept the file can leave a second copy. Drive's
  resumable uploads would avoid both; they are not used yet.
- Uploads were tested against scripted answers and a local server that
  checks the multipart body, not against Google's own servers, as the
  tests have no Google account.
- The page was checked in Chromium: the grid, opening, moving with the
  arrow keys, closing with Escape, the caption and the escaping, with no
  script errors. It was not tried in Firefox or Safari, or on a phone.
