# 0043: White balance picked from the photo, colour by hue, noise reduction, clarity, dehazing and lens corrections

Status: accepted

## Context

The edit panel had Picasa's fixes, a tone curve, local areas and effects
(ADR 0030), worked at 16 bits (ADR 0041). It lacked tools that
Lightroom, darktable and FastStone offer and that photos often need:

- White balance by pointing at something grey. Warmth only slides the
  colour between blue and yellow, so a green or magenta cast stayed.
- Colour by hue: making the sky a deeper blue or skin less orange without
  touching anything else.
- Noise reduction, for photos taken in dim light and raw files developed
  without the camera's own.
- Clarity and dehazing: more punch in the middle-sized detail, and the
  veil of haze over a distant view taken away.
- Lens corrections: barrel and pincushion distortion, the converging
  lines of a building photographed looking up, dark corners and coloured
  fringes at edges.

The recipe is pure and lives in the catalog, the CPU draws it at 16 bits,
and a graphics card draws most of it too (ADR 0021). Red-eye, patches and
local areas are found on the camera picture through the recipe's mapping,
so anything that moves pixels must stay invertible.

## Decision

- **White balance** is a pick: a press with the brush asks the shell for
  the photo's colour there, averaged over 7 by 7 pixels of a copy 1024
  pixels across, and the recipe keeps red and blue gains, in thousandths
  of green's, from a quarter to four times. They are set so the colour
  picked becomes grey of the same brightness. A colour with any channel
  within about 4 levels of black or white is refused with a word why: it
  says nothing of the light. The gains go into each channel's tone table before tone, so the
  graphics card draws white balance as it draws the rest of tone; the
  tables are per channel whenever a balance is set.
- **Colour by hue** has eight bands (red, orange, yellow, green, aqua,
  blue, purple, magenta), each with a hue shift of up to 30 degrees, a
  saturation change and a lightness change. A colour between two bands
  takes from both by how near it is. Lightness moves in proportion to the
  colour's saturation, so greys never change. It comes after the grade
  (saturation, warmth, finish).
- **Noise reduction** (0 to 100) and **clarity** and **dehaze** (-100 to
  100) use the guided filter (He, Sun and Tang, 2010), which smooths
  along a guide picture's edges and so keeps them, built from box means
  that cost the same at any reach:
  - Noise reduction smooths brightness a little and colour (each channel
    less the brightness) much more, both along the brightness's edges, as
    the eye sees colour noise more and colour detail less. Its reach is
    for the photo at full size and shrinks with the picture drawn, so the
    viewer's preview shows what an export will.
  - Clarity adds back the brightness less a smooth copy of itself, over
    a reach of a sixtieth of the long side, weighted towards the middle
    tones so that blacks and whites do not clip. Below nought it softens.
  - Dehazing follows the dark channel (He, Sun and Tang, 2009): haze
    lifts the darkest colour of every patch towards the light of the
    sky. On a copy no more than 256 pixels across, the sky is the
    average colour of the haziest thousandth, and the light let through
    is worked out from each patch's darkest colour, spread back to full
    size along the photo's edges with the guided filter, and kept above
    a tenth so the far distance does not turn to noise. Below nought,
    haze is laid over evenly instead.
  - They are worked in the order a photographer expects: noise reduction
    and dehazing before tone, clarity after it.
- **Lens and perspective** corrections are a warp in the recipe's
  mapping, after the crop and straightening:
  - Upright and sideways are a keystone, a projection, so straight lines
    stay straight; the far edge is narrowed or widened by up to 60% of
    its distance from the middle.
  - Distortion is a radial stretch growing with the square of the
    distance, up to 20% at the corners.
  - The warp is enlarged just enough, by bisection, that every edge reads
    from inside the photo, so there are no empty corners. The mapping can
    be undone (the stretch by Newton's method), so red-eye, patches and
    local areas still land where they were put.
  - Vignetting lightens or darkens with the square of the distance from
    the middle; the red and blue fringes read red and blue up to 0.4%
    nearer the middle or further out than green, at the corners, which
    closes the coloured edges a lens leaves.
- Noise reduction, clarity, dehazing, colour by hue and the lens
  corrections are drawn by the CPU; the graphics card draws white
  balance, and passes the rest to the CPU as it does red-eye.
- The panel: "Pick white balance…" and its reset under Colour, with
  colour by hue tucked below; noise reduction, clarity and dehaze under
  Detail; and "Lens and perspective" tucked away after it. Each is kept
  in the sidecar, like every other edit.

## Consequences

- Timed on four cores, release build, the whole picture: on 6000 by 4000
  pixels, noise reduction took 4.0 s, clarity 1.4 s, dehazing 1.5 s,
  colour by hue 0.4 s, distortion 0.5 s and the fringes with vignetting
  0.6 s, against 0.2 s for exposure alone; on 2048 by 1365, the size
  the viewer draws, 0.25 s, 0.09 s, 0.11 s, 0.04 s, 0.05 s and 0.06 s.
- The tests check each tool's direction and what it leaves alone: noise
  smoothed and an edge kept sharp, colour noise smoothed more than
  brightness, less reach on a smaller copy; clarity widening a step and
  leaving flat parts; dehazing raising the far part's contrast by half
  again or more and
  finding a bluish sky, and its opposite veiling; a picked warm colour
  made grey within two levels, and the card drawing a white balance as
  the CPU does; each lens correction moving pixels without leaving the
  picture, and every mapping undone to within a millionth.
- None of this has been compared with Lightroom's or darktable's
  results on real photos: the tools are their own, and their scales
  differ from those programs' sliders.
- There is no automatic lens profile: the corrections are set by eye. A
  lens database (lensfun is LGPL) is not under a licence `deny.toml`
  allows.
