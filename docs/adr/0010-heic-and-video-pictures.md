# 0010: HEIC is decoded in Rust; video frames come from an ffmpeg program

Status: accepted

## Context

Phones save photos as HEIC, and Canon and Sony cameras save HEIF as `.HIF`.
Until now these showed a placeholder. The usual decoder, libheif, is
LGPL-3.0 and needs libde265 (LGPL) for HEVC. Neither is on the licence
allowlist, and linking LGPL C code into a Rust binary makes shipping harder.

Videos showed a play mark only. Decoding video in-process means linking
FFmpeg or GStreamer, which are large, LGPL or GPL, and C.

## Decision

- HEIC and HEIF are decoded by two pure-Rust crates, chosen after decoding
  the Nokia HEIF conformance files, libheif's own example, a 12-megapixel
  photo and a 10-bit picture with both crates and with libheif 1.17:
  - **zune-heic** (MIT, Apache-2.0 or Zlib) goes first. It matched libheif
    pixel for pixel on every file both could read, was about twice as fast
    as the other crate on the 12-megapixel photo, and read one conformance file the
    other could not. It refuses 10-bit pictures.
  - **heic-rs** (MIT or Apache-2.0) takes what zune-heic refuses. It reads
    10-bit pictures, but on 8-bit ones it differed from libheif by up to 71
    levels, so it is only the fallback.
  - The AGPL `heic` crate was ruled out by its licence.
- Files are recognised as HEIF by the brands in their `ftyp` box, not by
  extension. Both decoders apply the stored rotation, mirroring and crop, so
  the Exif orientation a HEIC file also carries is not applied again.
- A file's pixel count is checked from its header before zune-heic runs;
  past 256 megapixels only heic-rs, which has the same ceiling built in, is
  tried.
- A video's picture is one frame, a second in (the first frame for shorter
  clips), taken by an `ffmpeg` program found beside the app or on the PATH.
  It runs as a separate process with no console window, the input path is
  given through ffmpeg's `file:` protocol so no name can select another
  protocol, its output is capped at 64 MiB, and it is stopped after 20
  seconds. Videos are never read into memory. Without ffmpeg, videos keep
  the placeholder. The viewer's Play button opened them in the system
  player; since ADR 0035 they play in the viewer, through the same ffmpeg.

## Consequences

- HEIC photos show, export as JPEG or PNG, and take edits like any other
  photo. Their dates, cameras and places were already read from Exif.
- 10-bit HEIF shows slightly differently from libheif. Neither decoder reads
  AVIF; AVIF files still showed a placeholder until ADR 0040.
- HEVC is covered by patents in many countries. The crates' licences cover
  their code only. Whoever distributes builds should decide whether that
  matters for them.
- Video pictures depend on a program the user installs. Nothing about
  videos was read through it except the one frame (ADR 0035 adds playing
  and trimming). Video dates were not read from the video file itself
  until ADR 0036.
