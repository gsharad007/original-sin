# 0021: The graphics card draws edits where it is faster

Status: accepted; deep photos go onto the card at their depth since ADR 0054

## Context

Every move of an edit slider redraws the photo for the viewer, up to 2560
pixels on the long side, on the CPU. That takes 0.05 to 0.11 s for a
12-megapixel photo on four cores (see `0017-speed-and-a-quieter-screen.md`).
The request was to use the graphics card where there is one and it is
faster.

The workspace forbids `unsafe` code. That rules out calling OpenGL through
`glow`, which egui's own renderer uses. Most other long work gains little
from a card:

- Making thumbnails is mostly JPEG decoding, which stays on the CPU, and
  scaled decoding already skips most of the pixels.
- Hashing, reading metadata and writing sidecars are file work.
- The face and content models run through tract, which has no graphics
  card backend.

## Decision

- A new crate, `sin-gpu`, draws edits with wgpu: a safe API over Vulkan,
  DirectX 12 and OpenGL. It runs apart from egui's renderer.
  - It keeps a copy of the decoded photo on the card.
  - One shader draws a recipe:
    - crop, straightening and rotation, given as three corners of the photo;
    - the tone tables: exposure, contrast, shadows, midtones, highlights,
      levels and the automatic fixes;
    - saturation, warmth, black and white, and sepia;
    - the CPU's 7×7 sharpening kernel;
    - four samples a pixel when shrinking.
- The CPU still works out the tone tables, with the same code. It also
  counts levels for the automatic fixes on a 512-pixel copy. So the card
  and the CPU agree, and tests check it across nine recipes:
  - at full size, the mean difference is under a quarter of a level, and
    the most is 4 levels;
  - shrunk to fit, the mean is under 1 level, and the most is 6.

  Since ADR 0041 the CPU works at 16 bits, and the card keeps fractions
  until the end as it does.
- The CPU draws red-eye, which is local and rare. Untouched photos are not
  developed at all.
- When the window opens, a card is looked for in the background.
  - By default only real graphics cards are used. Software renderers
    (llvmpipe, softpipe, lavapipe, SwiftShader, Microsoft's basic renderer)
    are known by name or by the type of device they report.
  - `SIN_GPU=off` turns the card off. `SIN_GPU=any` lets software
    renderers draw too.
- The card is used only where it proves faster. The first edit without
  sharpening is drawn both ways and timed, and so is the first edit with
  it. From then on, the faster way draws that kind of edit. The card draws
  twice in that test, so putting the photo on it is not counted. Sharpening
  is timed apart because it asks far more of a card than of the CPU.
- A card that reports an error, or loses its device, is marked broken, and
  the CPU draws from then on. No test breaks a card on purpose, so this
  path is untested.
- At most three photos stay on the card, as many as stay decoded.
- When a card is found, the editor says so under its buttons: "Drawn on
  <card> when that is faster."

## Consequences

- This container has no graphics card and no Vulkan driver. The only
  adapter is Mesa's llvmpipe, through OpenGL. Timed on it, a 12-megapixel
  photo drawn at 2560 × 1920:

  | Edit | CPU | llvmpipe |
  | --- | --- | --- |
  | exposure | 26 ms | 43 ms |
  | automatic fixes and saturation | 33 ms | 49 to 54 ms |
  | sepia, straightening and sharpening | 0.13 s | 1.03 s |
  | putting the photo on the card, once | | 59 ms |

  Software renderers lose. That is why they are refused by default, and
  why each kind of edit is timed. No real graphics card was timed.
- Checked in the real app with `SIN_GPU=any`. The editor named llvmpipe,
  and sepia, exposure and sharpening drew correctly.
- CI installs Mesa's software OpenGL on Linux and sets `SIN_REQUIRE_GPU=1`,
  so the card tests fail rather than skip. Windows runners skip them when
  they find no adapter.
- wgpu brings 13 more crates into the lock, all under licences
  `deny.toml` already allows.
