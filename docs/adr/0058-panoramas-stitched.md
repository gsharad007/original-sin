# 0058: Panoramas stitched from photos taken turning the camera

Status: accepted

## Context

A view too wide for the lens is taken as a row of overlapping photos,
turning the camera from one spot, and needs stitching into one picture.
Phones do it while the photos are taken; cameras leave it to a program
afterwards, and until now that program was not this one.

Stitching has four parts: finding where photos overlap, placing them all
together, evening out their light, and blending them so that no seam
shows. Brown and Lowe's "Automatic panoramic image stitching using
invariant features" (2007), behind Hugin, OpenCV's stitcher and most
others, is the usual way. It places each photo by a full turn in three
dimensions, refined by bundle adjustment. That is more than a row of
photos needs: turning the camera about the vertical slides each photo
along a cylinder around it, and what is left (a little tilt, a slightly
wrong focal length) is close to a turn and a scale of the plane.

## Decision

- Tools › Stitch a panorama stitches the chosen photos, two to sixteen of
  them, in any order; videos are left out. It runs in the background with
  progress, and can be stopped.
- **The cylinder.** Each photo is read as the library shows it, turned
  upright and raw files developed, and made small (1000 pixels on its
  longer side) to line up. It is drawn onto a cylinder whose radius is
  its focal length in pixels. That comes from its 35 mm equivalent, or,
  when only the focal length is given, from the size of the sensor that
  cameras such as Canon's give as pixels to the inch or centimetre (the
  crop factor must come out between 0.5 and 8). With neither, a 28 mm
  equivalent is assumed, a phone's main camera or a compact's widest.
- **Corners.** Corners are found on the cylinder by Harris and Stephens'
  measure, the strongest in each square of 16 pixels, at most 1000 to a
  photo, placed between pixels by the curve of the measure. Each is told
  by an 8 × 8 grid of the light around it, 2.5 pixels apart, blurred and
  made even in brightness and contrast (after MOPS); they are not turned
  or scaled, as neighbouring photos on the cylinder differ by little more
  than a slide.
- **Overlaps.** Every pair of photos is compared. Corners that are each
  other's best match, and clearly better than the next (Lowe's ratio of
  0.8), are matched. A similarity (a slide, a turn of under 0.3 radians
  and a scale within 12 %) is fitted by RANSAC: 600 tries through two
  random matches, with the same random numbers every time, the best fitted
  again to all matches within 3 pixels. Two photos overlap when at least
  12 matches agree and more than 6 + 0.22 times the matches found (Brown
  and Lowe's test).
- **Placing.** The photo with the most matches is placed first, and the
  rest from it along the strongest overlaps (a maximum spanning tree).
  Every overlap whose matches land, at the median, within 8 pixels of
  each other once placed is then used to place all photos again together
  by least squares, so that small errors do not add up along the row; an
  overlap that closes a full circle does not agree and is left out. The
  photo whose middle is nearest the middle of the panorama is the anchor:
  the panorama is drawn on its cylinder, as level as it was taken, and is
  named after it. A photo that overlaps none of the others stops the
  stitching with its name.
- **Columns.** When the photos' middles spread further up and down than
  across, or a row cannot be found, every photo is turned a quarter and
  stitched again; the result is turned back. A column of photos taken
  tilting the camera up is stitched on a cylinder lying on its side.
- **Light.** Where two photos overlap, the mean light of each channel,
  sampled every second pixel and leaving out samples near black or white,
  should agree. Each photo's light is multiplied by a gain per channel
  found by least squares on the logarithms, the anchor's kept at one, no
  gain beyond four or below a quarter. The gains are applied to linear
  light, through a table of the 16-bit samples.
- **Crop.** The largest upright rectangle that the photos cover all of,
  found on the anchor's small cylinder a pixel at a time, is kept, a
  pixel in from its edges. No corner is left blank or filled in.
- **Drawing.** The panorama is drawn at the anchor's own scale, made
  smaller if it would pass 40 megapixels. Each photo is read again at
  full size, one at a time, and drawn onto the panorama with its light
  evened out (bilinear sampling, the photo's edge carried beyond it). Each
  pixel is taken from the photo that holds it nearest its middle, as a
  share of its reach on the cylinder, so seams fall midway through
  overlaps. The photos are blended in six bands of a Laplacian pyramid
  (Burt and Adelson, 1983) with those choices as weights, each photo's
  part of the pyramid only as large as it is with room for the blur.
- **Saving.** The panorama is a JPEG of quality 92, `name (Panorama).jpg`
  beside the anchor. Its EXIF keeps the anchor's camera, lens, date and
  place, and its XMP what a copy of the anchor carries, as for merged
  exposures (ADR 0057). Panoramas and merged exposures share the code
  that reads the photos, saves the result and blends by pyramids.

## Consequences

- On made-up photos of 480 × 360 taken at a 28 mm equivalent turned 35°
  apart, each photo is placed within a pixel of where it turned to, with
  no turn or scale to speak of; a photo leaning 3° is found leaning within
  0.3°; one let in 60 % of the light is brightened to match within 3 %;
  photos taken tilting up make a tall panorama. The panorama of three such
  photos differs from the scene it shows by 0.5 % on average, against
  1.3 % for the same scene a pixel off.
- On six photos of a river from OpenCV's test data (Canon EOS 40D,
  3888 × 2592, at 25 mm), the stitch took 5.0 s on four cores in a
  release build and made a panorama of 10688 × 2232 with no seam to be
  seen at full size. The sensor size gave a 40 mm equivalent: overlaps
  had 30 to 150 matches and every scale came within 0.6 % of one. With
  the 28 mm assumption instead, overlaps had less than half the matches
  and scales were off by up to 5 %, but the panorama still came out whole.
  OpenCV's six photos of a flat map, taken in a 3 × 2 grid moving the
  camera, came out as one map, though a flat subject shot moving the
  camera is not what the cylinder is for.
- Five made-up 12-megapixel JPEGs stitched into 29 megapixels in 5.9 s
  on four cores: reading and lining up took 0.75 s, drawing 4.5 s and
  saving 0.5 s. Memory peaked at about 1 GB.
- Moving subjects are not removed: a person who moved between photos may
  be cut by a seam or show twice. Parallax, from turning the camera about
  the wrong point, shows where near and far things meet across a seam.
- A full circle is not closed: its ends repeat a little of each other. A
  fisheye or a very wide lens, beyond about 120° across, is not drawn
  well on the cylinder. Multi-row panoramas are placed by slides on one
  cylinder, which suits rows close together; a tall sweep of several rows
  bends.
- Lens distortion and vignetting are not corrected first: barrel
  distortion bends straight lines a little at seams, and dark corners show
  as soft shading that the blend spreads.
- The JPEG keeps 8 bits a channel; a panorama of raw files loses their
  depth. Crop and edits of the photos are not used.
