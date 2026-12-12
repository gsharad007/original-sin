# 0059: Slideshow videos made from photos, with music

Status: accepted

## Context

The viewer already plays a slideshow on screen, but that cannot be sent to
anyone. A video can: it plays on a television, in a family chat or on a
phone, with music under it. Picasa made such movies of chosen photos, and
phones now make them by themselves.

Videos are already read, played and trimmed through an `ffmpeg` program on
the PATH or beside the app, never linked in (ADR 0035). ffmpeg can also make
a slideshow by itself, through its `zoompan` and `xfade` filters, but those
need every photo opened as an input, scaled per frame without sub-pixel
steps (so slow zooms judder), and an edited photo would first have to be
saved somewhere. Drawing the frames here, from the photos as the library
shows them, and handing only the encoding to ffmpeg avoids all three.

## Decision

- Tools › Make a slideshow video… opens a dialog for the chosen photos in
  the order shown, or every photo shown when fewer than two are chosen;
  videos are left out, and at most 1000 photos are used. It runs in the
  background with progress, and can be stopped.
- **Choices**, kept from one slideshow to the next: the size, 1080p
  (1920 × 1080), 720p, square (1080 × 1080) or tall (1080 × 1920) for
  phones; how long each photo shows, 3, 4, 6 or 8 seconds (4 at first);
  whether photos fade into each other or cut; whether they zoom slowly; and
  music, any file ffmpeg can play the sound of, chosen through the system's
  own file dialog. The dialog tells how long the video will be.
- **Cards.** Each photo is read as the library shows it, with its edits and
  turn and raw files developed; one that cannot be read is passed over. It
  is drawn once onto a card the size of the frame: the whole photo as large
  as fits, over a copy of itself filling the frame, blurred (drawn an
  eighth the size, blurred with σ = 3, then enlarged) and darkened to 40 %,
  so there are no black bars and nothing is cut off.
- **Zoom.** A zooming card is drawn 10 % larger than the frame. Over the
  photo's time on screen, fades included, a frame goes from showing all of
  the card to showing the frame's size of its middle, in for one photo and
  out for the next. Each frame is scaled from the card by SIMD bilinear
  convolution with a crop that falls between pixels, so the zoom moves
  smoothly rather than a pixel at a time.
- **Fades.** One photo fades into the next over a second, centred on the
  change, or half the photo's time if that is shorter. The two frames are
  mixed in whole numbers, as shares of 256. The first photo comes out of
  black over half a second and the last goes back into it over a second.
- **Encoding.** Frames, 30 a second, are drawn in order and written raw
  (8-bit RGB) to ffmpeg's input as they are drawn, while another thread
  reads the next photos, at most two ahead: no more than six cards are
  held, about 45 MB at 1080p with zoom. ffmpeg converts
  them to BT.709 colour at video levels, tagged so, and encodes H.264
  (libx264, preset veryfast, CRF 18, 4:2:0) when it has libx264, which most
  builds do, and MPEG-4 Part 2 otherwise. The MP4 has its index at the
  front, so it starts playing before it has all downloaded.
- **Music** is checked first, by having ffmpeg play a second of it: a file
  without sound is refused before any work. It is added in a second pass
  that copies the pictures as they are: played again from the start when
  shorter than the video, cut at its end, faded in over half a second and
  out over the last two, as AAC at 192 kb/s. It is a second pass because
  the video's length is only known once unreadable photos are passed over.
- **Saving.** The video is `Slideshow.mp4` in the library's Slideshows
  folder, or `Slideshow (2).mp4` and on, the name taken before drawing
  begins. Stopping it or failing removes everything written. The library is
  then read again to show the new video, as after a trim (ADR 0035).

## Consequences

- Twelve photos (six 10-megapixel JPEGs from a Canon EOS 40D and six scans
  of a map) at 1080p, 4 seconds each, with fades, zoom and music, made a
  48-second video of 23.6 MB in 19.6 s on four cores in a release build:
  2.4 times faster than it plays. At 720p without music it took 8.1 s.
- Encoding is most of the work: libx264 at 1080p takes about 0.3 s of four
  cores per second of video. Its veryfast preset at CRF 18 was chosen over
  fast at CRF 20: half the time for the same size, and an SSIM of 0.9935
  against 0.9946 when the same video was encoded both ways. The first
  version, with its own bilinear sampling and fades mixed in floating
  point, took 76 s for the same video; the SIMD scaling and whole-number
  mixing halved that, and the preset halved it again.
- Frames from the video were looked at by eye: the first photo coming out
  of black, a zoom with the blurred copy filling the sides, two photos
  half way through a fade, and the last going to black.
- The zoom always heads for the middle of the photo, not to a face or what
  the photo shows; there are no titles, captions or other transitions; the
  music is one track, not fitted to its beat; and the photos keep the order
  shown. Videos are left out rather than played within the slideshow.
- Colour is 8-bit at standard dynamic range: a photo of high dynamic range
  shows as the app tone maps it. Hardware encoders (NVENC, Quick Sync,
  VideoToolbox) are not used.
- Without libx264, the MPEG-4 Part 2 video is larger for the same look and
  some phones and televisions will not play it. Without ffmpeg, making a
  slideshow says that it needs ffmpeg.
