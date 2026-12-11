# 0057: Bracketed exposures merged into one photo

Status: accepted

## Context

A scene with deep shade and bright sky can be kept by taking it several
times at different exposures, a bracket, which most cameras do at one
press. The bracket has to be merged into one picture for it to be any use,
and until now the app sent people to another program for that.

There are two ways to merge exposures:

- **Radiance and tone mapping** (Debevec and Malik, 1997): work out the
  camera's response from the photos and their exposure times, build one
  picture of the scene's light, then bring that down to a screen. It needs
  the exposure times (EXIF may lack them, or round them), a good guess at
  the response, and then a tone mapper whose look has to be chosen.
- **Exposure fusion** (Mertens, Kautz and Van Reeth, 2007): weigh each
  photo, pixel by pixel, by how well it shows that part, and blend the
  photos as they are. It needs nothing but the pictures, gives a picture
  ready to show, and leaves no settings to choose.

A bracket taken by hand moves a few pixels between frames, so the photos
have to be lined up first. Ward's median threshold bitmaps (2003) do that
regardless of exposure, because splitting each photo at its own median
grey gives nearly the same dark and light shapes whatever the exposure.

## Decision

- Tools › Merge exposures (HDR) merges the chosen photos, two to nine of
  them, in the order shown; videos are left out. Fewer or more, and the
  app says what it wants. It runs in the background like the other tools,
  with progress, and can be stopped.
- Each photo is read as the library shows it, turned upright, raw files
  developed with the camera's look, at 16 bits a channel. Edits are not
  applied. All must be the same size once turned.
- The photo of middle brightness (by its mean grey, the middle one of the
  sorted bracket) is the reference: the others are lined up to it, and the
  result is named after it and keeps its details.
- **Lining up** (Ward 2003): each photo's grey is halved into a pyramid
  and split at its median into light and dark, greys within 4 of the
  median left out as noise. From the coarsest scale to the finest, each
  photo tries the nine shifts of one pixel around its doubled shift from
  the scale before, keeping the one where it differs from the reference in
  the fewest sure pixels of their overlap (which must be more than half).
  The scales reach 4 % of the shorter side, but the coarsest keeps at
  least 32 pixels on its shorter side; a 24-megapixel photo gets six, and
  shifts of up to 127 pixels. Only shifts are found, not turns.
- The result is cut to the part every photo covers.
- **Fusion** (Mertens 2007): each photo's weight at a pixel is its
  contrast (the Laplacian of its grey) times its saturation (the spread of
  its channels) times how near mid-grey it is (a Gaussian of 0.2 about
  0.5, per channel). Each of contrast and saturation has 0.01 added,
  unlike in the paper, so that a flat grey part, where both are nought in
  every photo, is still weighed by its exposure rather than by nothing.
  The weights are blurred into a Gaussian pyramid, each photo's channels
  broken into a Laplacian pyramid (the 5-tap binomial kernel), and at each
  scale the detail is summed by weight and divided by the weights' sum. The
  pyramid stops when its shorter side is 8 pixels or less, at most 16
  scales. The photos are read twice, once to line them up and once to
  blend them, one at a time, so that only one is held whole.
- **Saving**: the result is a 16-bit TIFF, `name (HDR).tif`, beside the
  reference (`name (HDR) (2).tif` and so on if taken), compressed with
  Deflate and the horizontal predictor, in strips of 32 rows. Its EXIF
  keeps the reference's camera and lens (make, model, lens make and model,
  focal length and its 35 mm equivalent), the date it was taken as the
  library knows it, and its place as GPS. Its XMP packet holds the
  reference's creator, copyright, caption, tags, stars and colour label, as
  an exported copy's does; not its face areas. The new
  photo joins the library at once, chosen and in focus, and a rescan
  reads in the file what the library was told.

## Consequences

- Nothing is guessed about the camera: brackets without exposure times,
  JPEGs from phones and raw files merge alike, and the result needs no
  tone mapping. It looks like the photos, not like an HDR rendering, which
  is what fusion is known for; it cannot be pushed further afterwards the
  way a radiance picture could.
- Anything that moves between frames (people, leaves, water, clouds)
  shows as a faint double: there is no ghost removal. A bracket turned
  between frames, as a hand-held camera may be, is lined up only at its
  centre and blurs towards its edges. A tripod gives the best results.
- A small, very bright spot takes some of its coarse levels from what is
  around it, as fusion does, so it can come out a little greyer than in
  the darkest photo.
- Shifts of (3, −2) and (−5, 4) in a bracket of 1/8, 1 and 8 times the
  light of a made-up scene of 512 × 384 are found exactly, and the result
  is cut to 504 × 378. Three identical photos fuse into themselves within
  2 levels of 65,535. On a scene of bright sky over deep shade, the fused
  sky (51,466 ± 4,245) keeps the texture of the darkest photo
  (50,715 ± 4,264), and the shade is lifted from 6,337 in the middle
  exposure to 15,398, near the brightest photo's 16,308.
- Merging three 24-megapixel photos took 0.47 s to line them up and 3.1 s
  to fuse them on four cores in a release build, on top of reading them,
  and needed 1.66 GB at its peak with all three held at once; the app holds
  one at a time, so it needs less.
- The TIFF is large (16 bits a channel, losslessly compressed); a
  24-megapixel merge is tens of megabytes. Programs that read 16-bit TIFF
  open it with its EXIF and XMP; the library shows it at its depth
  (ADR 0054).
