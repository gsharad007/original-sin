# 0044: Edit presets: a photo's look kept by name and given to others

Status: accepted

## Context

Edits could be copied from one photo and pasted on others (ADR 0009),
but pasting copies everything, the crop and red-eye fixes included, and
only for as long as the app runs. Lightroom, darktable and FastStone all
keep named presets of the settings that suit any photo, to give in one
click to a whole shoot.

## Decision

- A preset is a name and a look. The look is the recipe less what is
  placed on its own photo's picture: the crop, the straightening, red-eye
  fixes, patches, local areas and the focal circle. Everything else is
  kept: tone, colour, the curve, the white balance, colour by hue,
  detail, the lens corrections and the effects.
- Giving a preset (`Adjust::Look`) replaces each chosen photo's look with
  the preset's, and keeps that photo's own crop, straightening and placed
  fixes. It is one edit, saved to the sidecars and undone like any other.
- In the edit panel, a tucked "Presets" section lists each preset as a
  button to give it and a button to forget it, and keeps the photo's
  look under a name typed below. A name already used is replaced. A photo
  whose look is untouched cannot be kept. The grid's Edits menu has
  "Apply preset" for every chosen photo.
- Presets are kept with the app's settings, not in a library, so they
  serve every library. Each is one line: its name, then each setting as
  it is written to the sidecar (`Exposure=30`), apart by tabs. A line
  with no name, or a setting not known, is passed over, and nothing
  placed on a picture is ever read back into one.

## Consequences

- A look can be carried across shoots and libraries in one click, without
  disturbing each photo's crop.
- Presets are this app's own: Lightroom's and darktable's are not read,
  and these are not written for them.
- A preset with the focal black and white effect keeps the effect's
  settings but not its circle, so it gives nothing until the circle is
  placed on the photo.
