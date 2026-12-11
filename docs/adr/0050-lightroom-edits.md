# 0050: Lightroom's edits are shown as near as this app's sliders go

Status: accepted

## Context

Lightroom and Camera Raw keep their edits as settings in the XMP packet:
in a sidecar beside a raw file, or inside a JPEG, TIFF or DNG. Someone
moving a collection over finds every edited photo shown as it came from
the camera, which looks like lost work. This app's recipe (ADR 0009) has
sliders of its own, most with a counterpart in Lightroom's basic panel,
but not the same scales, and not every Lightroom tool.

## Decision

- Settings in Camera Raw's namespace are read from the sidecar and, for a
  photo without one, from the packet in the photo (ADR 0049). Only
  process version 2012 and later names are read. They come to a recipe
  as follows:
  - exposure: 66 of this app's units for each stop, so the slider's ±100
    holds a stop and a half;
  - contrast: halved, as Lightroom's is an S curve and this app's a
    straight slope;
  - highlights, shadows, clarity and dehaze: one to one;
  - blacks taken down and whites taken up: this app's black and white
    levels, a quarter of the slider each; the other way there is nothing
    to match;
  - saturation plus half the vibrance: saturation;
  - the shift in temperature a JPEG or TIFF gets: warmth. A raw file's is
    in kelvin, against a white balance this app does not know, and is not
    read;
  - luminance noise reduction: noise reduction;
  - black and white: the black and white finish;
  - the eight colour bands' hue, saturation and luminance: the same eight
    bands here;
  - the point curve (not the parametric one): the tone curve;
  - a crop, only when it is not tilted and the photo is not turned
    (`tiff:Orientation` absent or 1). There Lightroom's corners and this
    app's agree; otherwise they would have to be turned, and a guess at the
    wrong corner is worse than no crop.
- Settings marked as already applied to the pixels are ignored, as are
  settings that change nothing. Sliders past this app's ends stop there.
- The settings are only read. Once the user changes the photo here, this
  app writes its own recipe, and a `sin:Recipe="own"` mark beside
  Lightroom's settings when the sidecar still holds them, so that its own
  recipe is believed from then on. Lightroom's settings are left in the
  sidecar, untouched, for Lightroom.

## Consequences

- A collection edited in Lightroom opens looking much as it did there:
  close in tone and colour, cropped where the crop was simple. It is not
  the same picture: masks, local adjustments, spot healing, lens profiles,
  sharpening, grain, vignetting, split toning, camera profiles and raw
  white balance are not read.
- Changing a photo's edits here ends Lightroom's say over how this app
  shows it. Lightroom still shows its own edits; it does not read this
  app's.
- No file written by Lightroom was on hand. The settings in the tests were
  written to Adobe's published names, and the scales chosen by reasoning
  from what each slider does, not by comparing pictures.
