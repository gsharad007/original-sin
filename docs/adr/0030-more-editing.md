# 0030: Effects, a tone curve, healing and local adjustments

Status: accepted

## Context

Picasa had a third tab of edits beside its basic fixes and tuning: effects
such as glow, soft focus, film grain, tint, filtered and focal black and
white, and later a vignette. Many people chose it for that tab alone. Its
Retouch tool hid blemishes. Lightroom, darktable and digiKam add a tone
curve, spot healing and cloning, and radial and graduated filters that
change only part of a photo, the tools people miss most when they are not
there. The edit recipe of ADR 0009 had none of them.

## Decision

- The recipe gains a curve, patches, local adjustments and a set of
  effects. Like everything else in it they are whole numbers, compare and
  hash exactly, and are written to the sidecar as `sin:` properties only
  when they are on (`sin:Curve="64,40;192,215"`, `sin:Glow="30"`,
  `sin:Patches="heal 0.3,0.4,0.02;clone 0.5,0.5,0.03,0.6,0.5"`,
  `sin:Local="graduated 0.5,0,0.5,0.45 -30,0,0"`, and so on).
- The curve is up to sixteen points, each an input level and the output
  level it becomes, with black and white implied at the ends unless a
  point moves them. The line between points is a monotone cubic
  (Fritsch and Carlson), so it never overshoots or folds between two
  points. It is the last step of the tone tables, so the graphics card
  draws it with no change of its own.
- The effects are a vignette (darker or lighter corners), glow, soft
  focus (sharp in the middle, blurring towards the edges), film grain,
  a tint (one hue, keeping the light), black and white through a
  coloured filter, and focal black and white (colour kept in a circle
  on the camera picture, so it stays on the subject when the crop
  changes). They are drawn on the developed picture after tone and
  colour, in that order, then sharpening, then grain, so the grain is
  not sharpened.
- A patch is a circle on the camera picture, drawn after red-eye and
  before straightening, so it stays on the blemish when the crop changes.
  A clone copies another part as it is. A heal copies another part's
  texture and shifts it by how the light and colour around the spot
  differ from those around the part copied, measured at 24 places round
  the rim and spread smoothly across the patch, so the edge disappears.
  When the user does not say where to copy from, each heal looks in
  sixteen directions at two distances and takes the place whose rim
  matches best and whose middle is as plain as the spot's surroundings.
  The search is by fractions of the patch, so a thumbnail and the full
  photo pick alike. Patches fade out over the outer third of their circle.
- A local adjustment is a radial area (a circle, fading out over its
  outer half, or everything outside it) or a graduated one (full where
  it starts, nothing where it ends), on the camera picture, changing
  exposure, saturation and warmth there. They are drawn after tone and
  colour and before the effects, in one pass for all of them. A new
  graduated area starts darker, for a bright sky; a new radial one
  lighter, for a face.
- Blur sizes are fractions of the picture, so a thumbnail and the
  viewer look alike. Wide blurs are made on a copy shrunk by averaging
  blocks of pixels and read back smoothly, which costs a fraction of
  blurring the whole picture and looks the same. Grain is a fixed
  pattern from each pixel's place, so a photo looks the same each time.
- Effects, patches and local adjustments are drawn by the processor. A
  recipe with any of them, or with red-eye, is never sent to the graphics
  card.
- The edit panel shows the curve as a square to drag points in: a press
  away from the points adds one, a double or right click takes one
  away, and Reset curve straightens it. Effects have sliders, a hue
  slider with a swatch for the tint and the filter, and a brush that
  sets focal black and white's circle where the photo is clicked. The
  Heal brush covers each blemish clicked; the Clone brush takes turns,
  one click for the part to copy, the next for the spot to cover, with a
  cross marking the part picked. Patches already made are circled while
  either brush is in use. The Radial and Graduated brushes draw an area
  by dragging, its outline following the pointer; the areas drawn are
  listed, and the one chosen has its own sliders, can work outside its
  circle, and can be removed. The curve, local adjustments and effects
  start folded so the panel stays short.

## Consequences

- Picasa's best-loved effects, its Retouch, a proper curve, cloning and
  radial and graduated filters are there, applied to one photo or every
  chosen photo, previewed while the slider moves,
  copied and pasted with the rest of the recipe, and shown in the grid,
  the viewer, exports, prints and collages.
- A photo with an effect, a patch or a local adjustment is drawn by the
  processor even where a card would be faster.
- Healing works best on small blemishes on even ground such as skin or
  sky; it is not a content-aware fill for whole objects. Local areas are
  shapes, not painted masks.
- The curve is one curve for all three colours; there is no per-colour
  curve yet.
