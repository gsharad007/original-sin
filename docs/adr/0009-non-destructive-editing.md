# 0009: Edits are a recipe in the sidecar, drawn each time

Status: accepted

## Context

People expect a photo manager to crop, straighten, fix red eyes and lift a
dull photo, as Picasa's basic fixes and tuning did. The first rule of this
project is that originals are never changed, so an edit cannot be saved by
rewriting the photo. Picasa solved the same problem by keeping a list of
edits in `.picasa.ini` and drawing them on the fly; Lightroom and darktable
do it with their own sidecar fields.

## Decision

- An edit is a recipe, `Develop`, in `sin-catalog`: a crop, a straightening
  angle, red-eye spots, automatic contrast and colour, exposure, contrast,
  shadows, midtones, highlights, black and white points, saturation, warmth,
  sharpening and a finish (colour, black and white, sepia). It is pure data,
  held in whole numbers (ten-thousandths, tenths of a degree, -100 to 100)
  so recipes compare and hash exactly.
- The recipe is stored in the photo's XMP sidecar as `sin:` properties
  (`sin:Crop="0.1,0.1,0.9,0.9"`, `sin:Exposure="20"`, and so on), written
  only when they differ from untouched. ADR 0006's rule holds: other fields
  are kept, and the sidecar is written through a partial file and a rename.
- The order is fixed: red-eye on the photo as it comes from the camera, then
  straightening about the centre, enlarged just enough to leave no empty
  corner, then the crop as fractions of the straightened picture, then one
  lookup table per channel for tone, then the colour grade, then an unsharp
  mask. The user's quarter turns stay outside the recipe and are applied
  last, as before.
- `sin-library::develop` draws a recipe onto pixels. Before drawing, the
  photo is scaled down only as far as the part that will be shown allows,
  so a tight crop keeps its detail.
- Each edit is one `Edit::Develop(Adjust)`, so it goes through the same
  catalog change, undo history and sidecar writer as a star or a tag. An
  `Adjust` changes one setting, so a one-click fix on many photos keeps each
  photo's other settings. `Adjust::All` replaces the whole recipe, for paste
  and reset.
- Sliders preview without saving: the moving value is a draft in the app
  state, the viewer draws the draft, and letting go saves one undo step.
- The gallery keys pictures by their recipe. While a new one loads, the
  newest picture of the same photo stands in, so editing never flashes. The
  loader keeps the last three photos decoded, at one and a half times the
  screen, and drops queued requests a newer one for the same photo replaces.
- Export draws the recipe into JPEG and PNG copies and can stamp a line of
  text in a corner. The letters come from the Ubuntu typeface already in the
  build, filled by a small rasteriser over `skrifa` outlines, so no new font
  stack is added. "Original file" export stays a byte copy, without edits.

## Consequences

- An edit is undone, copied, pasted or reset like any other metadata, and
  removing the sidecar removes every edit.
- Other programs keep the `sin:` fields but do not draw them, and this app
  does not draw theirs. Leaving the app means exporting edited copies.
- Drawing edits costs time on every view. Untouched photos skip it; cropped
  thumbnails are made from the whole file, not the cached thumbnail.
- Look-alike hashes and the duplicate finder still see the file as it is.
