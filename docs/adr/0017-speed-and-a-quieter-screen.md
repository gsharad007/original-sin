# 0017: Pictures are decoded small and resized fast; the screen shows only what has something in it

Status: accepted

## Context

A pass over speed, memory and the look of the main screens, measured
before anything was changed. The measurements used a library of 20,000
small JPEGs in 6,807 day folders (2,000 with sidecars), 200 12-megapixel
camera JPEGs, and 100,000 photos made in memory and driven through the
app's state and view without a window, all in release builds on four cores.

What was already quick:

- Opening 20,000 photos: 0.29 s the first time, 0.19 s after; about 30 MB.
- Searching, filtering and sorting 100,000 photos: 3 to 14 ms a keystroke.
  Rating all of them: 0.11 s. Undo: 0.10 s.
- Drawing the grid: under 1.5 ms of the app's own time a frame on average
  at 100,000 photos, because only the rows on screen are laid out. When nothing moves,
  nothing is redrawn: 0% of a core while idle.

What was slow, all in decoding and resizing big photos:

- The viewer: 0.8 to 1.3 s before a 12-megapixel photo was sharp. Decoding
  took 40 ms; the rest went on two resizes with the `image` crate's
  triangle filter (to 3840, then to 2560 pixels), 0.2 to 0.9 s each.
- Thumbnails: 63 ms each from a 12-megapixel JPEG on one thread (decode
  40 ms whole, then shrink), 66 a second on four threads, with 154 MB at
  the peak.
- Sharpening in the editor: 0.25 s a change even once resizing was fast,
  nearly all of it the `image` crate's blur.

And on screen: the toolbar wrapped onto two rows in a common window size;
the sidebar listed empty sections ("Albums (0)") and empty filters
("Rejected 0"); a status line repeated the same sentence forever; sections
fell open or shut whenever their count changed; four boxes for typing
coordinates sat under every photo; and the library chosen last time did not
open until the user switched tabs and back.

## Decision

- Resizing uses `fast_image_resize` (MIT or Apache-2.0): SIMD convolution
  with a Catmull-Rom filter, which is sharper than the triangle filter it
  replaces, and 18 to 28 times faster at 12 megapixels. It is used for thumbnails, the viewer, the editor,
  prints and collages; the `image` crate stays as the fallback.
- A JPEG at least twice as big as needed is decoded at a half, a quarter or
  an eighth of its size by `jpeg-decoder` (MIT or Apache-2.0, from the
  `image` project), which skips most of the work; anything it cannot do
  (CMYK, 16-bit, broken files) goes to the usual decoder. Orientation is
  read from the file's Exif as before.
- The editor's sharpening blurs with a small Gaussian of its own, in two
  passes over rows in parallel.
- Thumbnails kept in memory are at least 600, and at least twice as many as
  the last frame drew, so small thumbnails on a big screen never push each
  other out and load again forever.
- The library chosen last time opens as the window does.
- The toolbar is one row: Tools and Undo on the left, order and size on
  the right, and the search box takes what is left. The sidebar lists only
  sections and filters with something in them (All photos always), keeps
  each section open or shut whatever its count, and sets thousands apart
  (20,000). The status line appears only while there is work, unsaved
  changes or a message. Typing coordinates is folded away under the place,
  and Clear place shows only when there is one.

## Consequences

Measured again the same way:

| | Before | After |
| --- | --- | --- |
| 12 MP photo made ready for the viewer (decode, keep, fit to 2560) | 0.75 – 1.3 s | 0.08 – 0.10 s |
| Viewer picture redrawn with no edits | 0.28 – 0.39 s | 0.02 – 0.03 s |
| Viewer picture redrawn with tone and sharpening | 0.25 – 0.27 s (fast resize already in) | 0.08 – 0.10 s |
| Thumbnail of a 12 MP JPEG, one thread | 63 ms | 19 ms |
| Thumbnails a second, four threads (12 MP / small) | 66 / 938 | 196 / 1,247 |
| Peak memory making thumbnails on four threads | 154 MB | 20 MB |

Tone and colour alone now redraw in 0.05 s, straightening in 0.11 s; those
were not timed before. Times leave out handing the picture to the graphics
card.

- Two more crates are built in, both pure Rust; `fast_image_resize` uses
  `unsafe` internally for its SIMD code. This app's own code still forbids
  it.
- Thumbnails made from now on are resampled a little differently, and look
  slightly sharper; those already in the cache are kept.
- An empty section can no longer be opened to read a hint about how to
  fill it; the Tools menu names each tool instead.
- Not changed: camera names are kept in lower case, which merging and
  search rely on, so the info panel shows "pixel 7". Thumbnails are made
  as they come on screen, not ahead of time; 0018 makes them ahead.
